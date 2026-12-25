//! Zero-allocation Windows-style key remapping engine.
//!
//! Tracks active KeyDown -> KeyUp remappings in a fixed 128-entry stack/static array
//! so keys can never get stuck even when modifiers are released mid-stroke.

use crate::app_detect::AppKind;
use crate::ffi::*;

#[allow(dead_code)]
pub mod kc {
    pub const A: u16 = 0;
    pub const S: u16 = 1;
    pub const D: u16 = 2;
    pub const F: u16 = 3;
    pub const H: u16 = 4;
    pub const G: u16 = 5;
    pub const Z: u16 = 6;
    pub const X: u16 = 7;
    pub const C: u16 = 8;
    pub const V: u16 = 9;
    pub const B: u16 = 11;
    pub const Q: u16 = 12;
    pub const W: u16 = 13;
    pub const E: u16 = 14;
    pub const R: u16 = 15;
    pub const Y: u16 = 16;
    pub const T: u16 = 17;
    pub const NUM_1: u16 = 18;
    pub const NUM_2: u16 = 19;
    pub const NUM_3: u16 = 20;
    pub const NUM_4: u16 = 21;
    pub const NUM_6: u16 = 22;
    pub const NUM_5: u16 = 23;
    pub const EQUAL: u16 = 24;
    pub const NUM_9: u16 = 25;
    pub const NUM_7: u16 = 26;
    pub const MINUS: u16 = 27;
    pub const NUM_8: u16 = 28;
    pub const NUM_0: u16 = 29;
    pub const JIS_RBRACKET: u16 = 30; // `[` on JIS
    pub const O: u16 = 31;
    pub const U: u16 = 32;
    pub const JIS_AT: u16 = 33; // `@` on JIS
    pub const I: u16 = 34;
    pub const P: u16 = 35;
    pub const RETURN: u16 = 36;
    pub const L: u16 = 37;
    pub const J: u16 = 38;
    pub const JIS_COLON: u16 = 39; // `:` on JIS
    pub const K: u16 = 40;
    pub const SEMICOLON: u16 = 41;
    pub const JIS_CLOSING_BRACKET: u16 = 42; // `]` on JIS
    pub const COMMA: u16 = 43;
    pub const SLASH: u16 = 44;
    pub const N: u16 = 45;
    pub const PERIOD: u16 = 47;
    pub const TAB: u16 = 48;
    pub const GRAVE_HANKAKU: u16 = 50; // 半角/全角 on JIS (HID 0x35)
    pub const BACKSPACE: u16 = 51;
    pub const ESC: u16 = 53;
    pub const LEFT_CMD: u16 = 55;
    pub const F5: u16 = 96;
    pub const JIS_EISU: u16 = 102; // 英数 (LANG2)
    pub const JIS_KANA: u16 = 104; // かな (LANG1)
    pub const PRTSC_F13: u16 = 105; // PrintScreen -> F13
    pub const INSERT_HELP: u16 = 114; // Insert -> Help on macOS
    pub const HOME: u16 = 115;
    pub const FORWARD_DELETE: u16 = 117; // Delete key
    pub const F4: u16 = 118;
    pub const END: u16 = 119;
    pub const F2: u16 = 120;
    pub const LEFT: u16 = 123;
    pub const RIGHT: u16 = 124;
    pub const DOWN: u16 = 125;
    pub const UP: u16 = 126;
}

const CTL_BITS: CGEventFlags =
    kCGEventFlagMaskControl | NX_DEVICELCTLKEYMASK | NX_DEVICERCTLKEYMASK;
const OPT_BITS: CGEventFlags =
    kCGEventFlagMaskAlternate | NX_DEVICELALTKEYMASK | NX_DEVICERALTKEYMASK;
const SHIFT_BITS: CGEventFlags =
    kCGEventFlagMaskShift | NX_DEVICELSHIFTKEYMASK | NX_DEVICERSHIFTKEYMASK;

#[inline]
pub fn strip_ctl(flags: CGEventFlags) -> CGEventFlags {
    flags & !CTL_BITS
}

#[inline]
pub fn strip_opt(flags: CGEventFlags) -> CGEventFlags {
    flags & !OPT_BITS
}

#[inline]
pub fn with_cmd(flags: CGEventFlags) -> CGEventFlags {
    flags | kCGEventFlagMaskCommand | NX_DEVICELCMDKEYMASK
}

#[inline]
pub fn with_opt(flags: CGEventFlags) -> CGEventFlags {
    flags | kCGEventFlagMaskAlternate | NX_DEVICELALTKEYMASK
}

#[inline]
pub fn with_shift(flags: CGEventFlags) -> CGEventFlags {
    flags | kCGEventFlagMaskShift | NX_DEVICELSHIFTKEYMASK
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveRemap {
    target_kc: u16,
    target_flags: CGEventFlags,
    force_flags_on_up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PassThrough,
    Suppress,
    Rewrite {
        keycode: u16,
        flags: CGEventFlags,
        emit_cmd_down_before: bool,
    },
    ReleaseSyntheticCmd,
}

/// Zero-cost trait for lazy environment interaction (monomorphized at compile time).
pub trait EnvQuery {
    /// Atomically flips cached Japanese IME state and returns the previous state.
    fn toggle_japanese_ime(&mut self) -> bool;
    /// Updates cached Japanese IME state when direct Eisu (102) / Kana (104) is pressed.
    fn set_japanese_ime(&mut self, is_ja: bool);
    /// Non-blocking ~1ns read of the cached frontmost app kind.
    fn frontmost_app(&mut self) -> AppKind;
    /// Finder-only text-input focus check (timeout-capped).
    fn is_focused_text_input(&mut self) -> bool;
    /// Triggers non-blocking app-switch refresh (e.g. after Alt+F4).
    fn note_app_switch(&mut self);
}

pub struct RemapEngine {
    active: [Option<ActiveRemap>; 128],
    pub alt_tab_active: bool,
}

impl RemapEngine {
    pub const fn new() -> Self {
        Self {
            active: [None; 128],
            alt_tab_active: false,
        }
    }

    #[inline]
    pub fn on_flags_changed(&mut self, flags: CGEventFlags) -> Action {
        if self.alt_tab_active && (flags & kCGEventFlagMaskAlternate) == 0 {
            self.alt_tab_active = false;
            return Action::ReleaseSyntheticCmd;
        }
        Action::PassThrough
    }

    #[inline]
    pub fn on_key_event<E: EnvQuery>(
        &mut self,
        is_down: bool,
        keycode: u16,
        flags: CGEventFlags,
        autorepeat: bool,
        env: &mut E,
    ) -> Action {
        let idx = keycode as usize;

        // ====================================================================
        // KeyUp path: O(1) lookup, always mirrors active KeyDown remap
        // ====================================================================
        if !is_down {
            if idx < 128 {
                if let Some(entry) = self.active[idx].take() {
                    let out_flags = if entry.force_flags_on_up {
                        entry.target_flags
                    } else {
                        flags
                    };
                    return Action::Rewrite {
                        keycode: entry.target_kc,
                        flags: out_flags,
                        emit_cmd_down_before: false,
                    };
                }
            }
            return Action::PassThrough;
        }

        // ====================================================================
        // Fast-path exit for plain alphanumeric typing (~95% of all keystrokes!)
        // When no Ctrl/Opt/Cmd is held and key isn't a special key, exit in ~3 instructions!
        // ====================================================================
        let mod_bits = flags & (kCGEventFlagMaskControl | kCGEventFlagMaskAlternate | kCGEventFlagMaskCommand);
        let has_shift = (flags & kCGEventFlagMaskShift) != 0;

        if mod_bits == 0 {
            match keycode {
                // Keep cached IME state 100% in sync when 無変換(->102) or 変換/カタカナ(->104) is pressed
                kc::JIS_EISU => {
                    env.set_japanese_ime(false);
                    return Action::PassThrough;
                }
                kc::JIS_KANA => {
                    env.set_japanese_ime(true);
                    return Action::PassThrough;
                }
                // 半角/全角 -> Instant zero-IPC English/Japanese toggle
                kc::GRAVE_HANKAKU if !has_shift => {
                    if autorepeat {
                        return Action::Suppress;
                    }
                    let target_kc = if env.toggle_japanese_ime() {
                        kc::JIS_EISU
                    } else {
                        kc::JIS_KANA
                    };
                    self.record(idx, target_kc, flags, true);
                    return Action::Rewrite {
                        keycode: target_kc,
                        flags,
                        emit_cmd_down_before: false,
                    };
                }
                // Shift + Insert -> Paste (Cmd + V), works everywhere including Terminals
                kc::INSERT_HELP if has_shift => {
                    let target_flags = with_cmd(0);
                    self.record(idx, kc::V, target_flags, true);
                    return Action::Rewrite {
                        keycode: kc::V,
                        flags: target_flags,
                        emit_cmd_down_before: false,
                    };
                }
                // PrintScreen (F13) -> Cmd+Shift+4 / Shift+PrintScreen -> Cmd+Shift+5
                kc::PRTSC_F13 => {
                    if autorepeat {
                        return Action::Suppress;
                    }
                    let target_kc = if has_shift { kc::NUM_5 } else { kc::NUM_4 };
                    let target_flags = with_shift(with_cmd(0));
                    self.record(idx, target_kc, target_flags, true);
                    return Action::Rewrite {
                        keycode: target_kc,
                        flags: target_flags,
                        emit_cmd_down_before: false,
                    };
                }
                // Home / End (with optional Shift for selection) -> Cmd+Left / Cmd+Right
                kc::HOME | kc::END => {
                    if env.frontmost_app() != AppKind::Terminal {
                        let target_kc = if keycode == kc::HOME { kc::LEFT } else { kc::RIGHT };
                        let target_flags = with_cmd(flags);
                        self.record(idx, target_kc, target_flags, true);
                        return Action::Rewrite {
                            keycode: target_kc,
                            flags: target_flags,
                            emit_cmd_down_before: false,
                        };
                    }
                    return Action::PassThrough;
                }
                // Browser F5 / Shift+F5 -> Cmd+R / Cmd+Shift+R
                kc::F5 => {
                    if env.frontmost_app() == AppKind::Browser {
                        let target_flags = with_cmd(flags);
                        self.record(idx, kc::R, target_flags, true);
                        return Action::Rewrite {
                            keycode: kc::R,
                            flags: target_flags,
                            emit_cmd_down_before: false,
                        };
                    }
                    return Action::PassThrough;
                }
                // Finder Explorer-style shortcuts (F2 rename, Enter open, Delete trash)
                kc::F2 if !has_shift => {
                    if env.frontmost_app() == AppKind::Finder && !env.is_focused_text_input() {
                        self.record(idx, kc::RETURN, 0, true);
                        return Action::Rewrite {
                            keycode: kc::RETURN,
                            flags: 0,
                            emit_cmd_down_before: false,
                        };
                    }
                    return Action::PassThrough;
                }
                kc::RETURN if !has_shift => {
                    if env.frontmost_app() == AppKind::Finder && !env.is_focused_text_input() {
                        let target_flags = with_cmd(0);
                        self.record(idx, kc::O, target_flags, true);
                        return Action::Rewrite {
                            keycode: kc::O,
                            flags: target_flags,
                            emit_cmd_down_before: false,
                        };
                    }
                    return Action::PassThrough;
                }
                kc::FORWARD_DELETE if !has_shift => {
                    if env.frontmost_app() == AppKind::Finder && !env.is_focused_text_input() {
                        let target_flags = with_cmd(0);
                        self.record(idx, kc::BACKSPACE, target_flags, true);
                        return Action::Rewrite {
                            keycode: kc::BACKSPACE,
                            flags: target_flags,
                            emit_cmd_down_before: false,
                        };
                    }
                    return Action::PassThrough;
                }
                _ => return Action::PassThrough,
            }
        }

        // ====================================================================
        // Modifier-held paths
        // ====================================================================
        let has_ctl = (mod_bits & kCGEventFlagMaskControl) != 0;
        let has_opt = (mod_bits & kCGEventFlagMaskAlternate) != 0;
        let has_cmd = (mod_bits & kCGEventFlagMaskCommand) != 0;

        // --------------------------------------------------------------------
        // Option (Alt) shortcuts (no Ctrl, no Cmd)
        // --------------------------------------------------------------------
        if has_opt && !has_ctl && !has_cmd {
            // Alt + 半角/全角 -> also toggles IME (Windows standard)
            if keycode == kc::GRAVE_HANKAKU && !has_shift {
                if autorepeat {
                    return Action::Suppress;
                }
                let target_kc = if env.toggle_japanese_ime() {
                    kc::JIS_EISU
                } else {
                    kc::JIS_KANA
                };
                let target_flags = strip_opt(flags);
                self.record(idx, target_kc, target_flags, true);
                return Action::Rewrite {
                    keycode: target_kc,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Alt + Tab -> Cmd + Tab (App Switcher)
            if keycode == kc::TAB {
                let starting = !self.alt_tab_active;
                self.alt_tab_active = true;
                let target_flags = with_cmd(strip_opt(flags));
                self.record(idx, kc::TAB, target_flags, true);
                return Action::Rewrite {
                    keycode: kc::TAB,
                    flags: target_flags,
                    emit_cmd_down_before: starting,
                };
            }

            // Navigation keys while Alt+Tab App Switcher is open
            if self.alt_tab_active
                && matches!(
                    keycode,
                    kc::LEFT | kc::RIGHT | kc::UP | kc::DOWN | kc::ESC | kc::Q | kc::H
                )
            {
                let target_flags = with_cmd(strip_opt(flags));
                self.record(idx, keycode, target_flags, true);
                return Action::Rewrite {
                    keycode,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Alt + F4 -> Cmd + Q (Quit app)
            if keycode == kc::F4 && !has_shift {
                if autorepeat {
                    return Action::Suppress;
                }
                env.note_app_switch();
                let target_flags = with_cmd(strip_opt(flags));
                self.record(idx, kc::Q, target_flags, true);
                return Action::Rewrite {
                    keycode: kc::Q,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Browser Back / Forward: Alt + Left / Alt + Right -> Cmd + [ / Cmd + ] (JIS)
            if (keycode == kc::LEFT || keycode == kc::RIGHT) && !has_shift {
                if env.frontmost_app() == AppKind::Browser {
                    let target_kc = if keycode == kc::LEFT {
                        kc::JIS_RBRACKET
                    } else {
                        kc::JIS_CLOSING_BRACKET
                    };
                    let target_flags = with_cmd(strip_opt(flags));
                    self.record(idx, target_kc, target_flags, true);
                    return Action::Rewrite {
                        keycode: target_kc,
                        flags: target_flags,
                        emit_cmd_down_before: false,
                    };
                }
            }

            return Action::PassThrough;
        }

        // --------------------------------------------------------------------
        // Control shortcuts (no Cmd)
        // --------------------------------------------------------------------
        if has_ctl && !has_cmd {
            // Ctrl + Insert -> Copy (Cmd + C), works everywhere including Terminals
            if keycode == kc::INSERT_HELP && !has_opt && !has_shift {
                let target_flags = with_cmd(strip_ctl(flags));
                self.record(idx, kc::C, target_flags, true);
                return Action::Rewrite {
                    keycode: kc::C,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Ctrl + Shift + Esc -> Force Quit dialog (Cmd + Option + Esc)
            if keycode == kc::ESC && has_shift && !has_opt {
                if autorepeat {
                    return Action::Suppress;
                }
                let target_flags = with_opt(with_cmd(strip_ctl(flags) & !SHIFT_BITS));
                self.record(idx, kc::ESC, target_flags, true);
                return Action::Rewrite {
                    keycode: kc::ESC,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            let kind = env.frontmost_app();

            if kind == AppKind::Terminal {
                // Keep raw Ctrl+C/D/Z/R/L/A/E/etc. untouched; map Ctrl+Shift+C/V/T/W/F/N -> Cmd+...
                if has_shift && !has_opt
                    && matches!(keycode, kc::C | kc::V | kc::T | kc::W | kc::F | kc::N)
                {
                    let target_flags = with_cmd(strip_ctl(flags) & !SHIFT_BITS);
                    self.record(idx, keycode, target_flags, true);
                    return Action::Rewrite {
                        keycode,
                        flags: target_flags,
                        emit_cmd_down_before: false,
                    };
                }
                return Action::PassThrough;
            }

            // Ctrl + Home / Ctrl + End -> Document top / bottom (Cmd + Up / Cmd + Down)
            if (keycode == kc::HOME || keycode == kc::END) && !has_opt {
                let target_kc = if keycode == kc::HOME { kc::UP } else { kc::DOWN };
                let target_flags = with_cmd(strip_ctl(flags));
                self.record(idx, target_kc, target_flags, true);
                return Action::Rewrite {
                    keycode: target_kc,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Word navigation & deletion (Ctrl+Left/Right/BS/Del -> Option+...)
            if !has_opt
                && matches!(
                    keycode,
                    kc::LEFT | kc::RIGHT | kc::BACKSPACE | kc::FORWARD_DELETE
                )
            {
                let target_flags = with_opt(strip_ctl(flags));
                self.record(idx, keycode, target_flags, true);
                return Action::Rewrite {
                    keycode,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Ctrl + Y -> Redo (Cmd + Shift + Z)
            if keycode == kc::Y && !has_shift && !has_opt {
                let target_flags = with_shift(with_cmd(strip_ctl(flags)));
                self.record(idx, kc::Z, target_flags, true);
                return Action::Rewrite {
                    keycode: kc::Z,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }

            // Browser Ctrl + H -> History (Cmd + Y), Ctrl + F5 -> Hard Reload (Cmd + Shift + R)
            if kind == AppKind::Browser && !has_opt {
                if keycode == kc::H && !has_shift {
                    let target_flags = with_cmd(strip_ctl(flags));
                    self.record(idx, kc::Y, target_flags, true);
                    return Action::Rewrite {
                        keycode: kc::Y,
                        flags: target_flags,
                        emit_cmd_down_before: false,
                    };
                }
                if keycode == kc::F5 {
                    let target_flags = with_shift(with_cmd(strip_ctl(flags)));
                    self.record(idx, kc::R, target_flags, true);
                    return Action::Rewrite {
                        keycode: kc::R,
                        flags: target_flags,
                        emit_cmd_down_before: false,
                    };
                }
            }

            // General Windows Ctrl + <key> -> Cmd + <key>
            if is_windows_ctrl_shortcut_key(keycode, has_shift) {
                let target_flags = with_cmd(strip_ctl(flags));
                self.record(idx, keycode, target_flags, true);
                return Action::Rewrite {
                    keycode,
                    flags: target_flags,
                    emit_cmd_down_before: false,
                };
            }
        }

        Action::PassThrough
    }

    #[inline]
    fn record(
        &mut self,
        idx: usize,
        target_kc: u16,
        target_flags: CGEventFlags,
        force_flags_on_up: bool,
    ) {
        if idx < 128 {
            self.active[idx] = Some(ActiveRemap {
                target_kc,
                target_flags,
                force_flags_on_up,
            });
        }
    }
}

/// O(1) bitset lookup for general Windows Ctrl+<key> -> Cmd+<key> mapping.
/// Compiles to a single bit-test instruction (`bt` / `lsr + and`) on ARM64!
const CTRL_TO_CMD_BITSET: u64 = (1 << kc::A)
    | (1 << kc::B)
    | (1 << kc::C)
    | (1 << kc::D)
    | (1 << kc::E)
    | (1 << kc::F)
    | (1 << kc::G)
    | (1 << kc::I)
    | (1 << kc::J)
    | (1 << kc::K)
    | (1 << kc::L)
    | (1 << kc::N)
    | (1 << kc::O)
    | (1 << kc::P)
    | (1 << kc::R)
    | (1 << kc::S)
    | (1 << kc::T)
    | (1 << kc::U)
    | (1 << kc::V)
    | (1 << kc::W)
    | (1 << kc::X)
    | (1 << kc::Z)
    | (1 << kc::NUM_0)
    | (1 << kc::NUM_1)
    | (1 << kc::NUM_2)
    | (1 << kc::NUM_3)
    | (1 << kc::NUM_4)
    | (1 << kc::NUM_5)
    | (1 << kc::NUM_6)
    | (1 << kc::NUM_7)
    | (1 << kc::NUM_8)
    | (1 << kc::NUM_9)
    | (1 << kc::MINUS)
    | (1 << kc::EQUAL)
    | (1 << kc::SEMICOLON)
    | (1 << kc::JIS_COLON)
    | (1 << kc::JIS_AT)
    | (1 << kc::JIS_RBRACKET)
    | (1 << kc::JIS_CLOSING_BRACKET)
    | (1 << kc::COMMA)
    | (1 << kc::PERIOD)
    | (1 << kc::SLASH)
    | (1 << kc::RETURN);

#[inline]
fn is_windows_ctrl_shortcut_key(keycode: u16, has_shift: bool) -> bool {
    if keycode < 64 && ((CTRL_TO_CMD_BITSET >> keycode) & 1) != 0 {
        return true;
    }
    keycode == kc::H && has_shift
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockEnv {
        ja: bool,
        app: AppKind,
        text_input: bool,
        switches: u32,
    }

    impl MockEnv {
        fn new(ja: bool, app: AppKind, text_input: bool) -> Self {
            Self {
                ja,
                app,
                text_input,
                switches: 0,
            }
        }
    }

    impl EnvQuery for MockEnv {
        fn toggle_japanese_ime(&mut self) -> bool {
            let was = self.ja;
            self.ja = !was;
            was
        }
        fn set_japanese_ime(&mut self, is_ja: bool) {
            self.ja = is_ja;
        }
        fn frontmost_app(&mut self) -> AppKind {
            self.app
        }
        fn is_focused_text_input(&mut self) -> bool {
            self.text_input
        }
        fn note_app_switch(&mut self) {
            self.switches += 1;
        }
    }

    #[test]
    fn test_hankaku_zenkaku_rapid_toggle_and_eisu_kana_sync() {
        let mut eng = RemapEngine::new();
        let mut env = MockEnv::new(true, AppKind::Normal, false);

        // Press 半角/全角 while JA -> Eisu (102), optimistic state flips to EN
        let d1 = eng.on_key_event(true, kc::GRAVE_HANKAKU, 0, false, &mut env);
        assert_eq!(d1, Action::Rewrite { keycode: kc::JIS_EISU, flags: 0, emit_cmd_down_before: false });
        assert!(!env.ja);

        // Autorepeat suppressed without flipping state
        assert_eq!(eng.on_key_event(true, kc::GRAVE_HANKAKU, 0, true, &mut env), Action::Suppress);
        assert!(!env.ja);

        // KeyUp mirrors 102
        let u1 = eng.on_key_event(false, kc::GRAVE_HANKAKU, 0, false, &mut env);
        assert_eq!(u1, Action::Rewrite { keycode: kc::JIS_EISU, flags: 0, emit_cmd_down_before: false });

        // Rapid second press immediately toggles back to Kana (104)
        let d2 = eng.on_key_event(true, kc::GRAVE_HANKAKU, 0, false, &mut env);
        assert_eq!(d2, Action::Rewrite { keycode: kc::JIS_KANA, flags: 0, emit_cmd_down_before: false });
        assert!(env.ja);

        // Direct 無変換 (-> Eisu 102) syncs state to false so next 半角/全角 sends Kana (104)
        assert_eq!(eng.on_key_event(true, kc::JIS_EISU, 0, false, &mut env), Action::PassThrough);
        assert!(!env.ja);
        let d3 = eng.on_key_event(true, kc::GRAVE_HANKAKU, 0, false, &mut env);
        assert_eq!(d3, Action::Rewrite { keycode: kc::JIS_KANA, flags: 0, emit_cmd_down_before: false });
    }

    #[test]
    fn test_ctrl_c_normal_vs_terminal_and_insert_keys() {
        let mut eng = RemapEngine::new();
        let ctl = kCGEventFlagMaskControl | NX_DEVICELCTLKEYMASK;
        let shift = kCGEventFlagMaskShift | NX_DEVICELSHIFTKEYMASK;

        let mut normal = MockEnv::new(false, AppKind::Normal, false);
        assert_eq!(
            eng.on_key_event(true, kc::C, ctl, false, &mut normal),
            Action::Rewrite { keycode: kc::C, flags: with_cmd(0), emit_cmd_down_before: false }
        );
        assert_eq!(
            eng.on_key_event(false, kc::C, 0, false, &mut normal),
            Action::Rewrite { keycode: kc::C, flags: with_cmd(0), emit_cmd_down_before: false }
        );

        let mut term = MockEnv::new(false, AppKind::Terminal, false);
        assert_eq!(eng.on_key_event(true, kc::C, ctl, false, &mut term), Action::PassThrough);
        assert_eq!(
            eng.on_key_event(true, kc::C, ctl | shift, false, &mut term),
            Action::Rewrite { keycode: kc::C, flags: with_cmd(0), emit_cmd_down_before: false }
        );
        // Ctrl+Insert -> Cmd+C and Shift+Insert -> Cmd+V even in Terminal
        assert_eq!(
            eng.on_key_event(true, kc::INSERT_HELP, ctl, false, &mut term),
            Action::Rewrite { keycode: kc::C, flags: with_cmd(0), emit_cmd_down_before: false }
        );
        assert_eq!(
            eng.on_key_event(true, kc::INSERT_HELP, shift, false, &mut term),
            Action::Rewrite { keycode: kc::V, flags: with_cmd(0), emit_cmd_down_before: false }
        );
    }

    #[test]
    fn test_alt_tab_and_force_quit() {
        let mut eng = RemapEngine::new();
        let mut env = MockEnv::new(false, AppKind::Normal, false);
        let opt = kCGEventFlagMaskAlternate | NX_DEVICELALTKEYMASK;
        let ctl_shift = kCGEventFlagMaskControl | NX_DEVICELCTLKEYMASK | kCGEventFlagMaskShift | NX_DEVICELSHIFTKEYMASK;

        assert_eq!(
            eng.on_key_event(true, kc::TAB, opt, false, &mut env),
            Action::Rewrite { keycode: kc::TAB, flags: with_cmd(0), emit_cmd_down_before: true }
        );
        assert!(eng.alt_tab_active);
        assert_eq!(eng.on_flags_changed(0), Action::ReleaseSyntheticCmd);
        assert!(!eng.alt_tab_active);

        // Ctrl+Shift+Esc -> Cmd+Option+Esc
        assert_eq!(
            eng.on_key_event(true, kc::ESC, ctl_shift, false, &mut env),
            Action::Rewrite { keycode: kc::ESC, flags: with_opt(with_cmd(0)), emit_cmd_down_before: false }
        );
    }

    #[test]
    fn test_home_end_browser_finder() {
        let mut eng = RemapEngine::new();
        let mut normal = MockEnv::new(false, AppKind::Normal, false);
        assert_eq!(
            eng.on_key_event(true, kc::HOME, 0, false, &mut normal),
            Action::Rewrite { keycode: kc::LEFT, flags: with_cmd(0), emit_cmd_down_before: false }
        );
        assert_eq!(
            eng.on_key_event(true, kc::Y, kCGEventFlagMaskControl, false, &mut normal),
            Action::Rewrite { keycode: kc::Z, flags: with_shift(with_cmd(0)), emit_cmd_down_before: false }
        );

        let mut browser = MockEnv::new(false, AppKind::Browser, false);
        assert_eq!(
            eng.on_key_event(true, kc::LEFT, kCGEventFlagMaskAlternate, false, &mut browser),
            Action::Rewrite { keycode: kc::JIS_RBRACKET, flags: with_cmd(0), emit_cmd_down_before: false }
        );
        assert_eq!(
            eng.on_key_event(true, kc::F5, 0, false, &mut browser),
            Action::Rewrite { keycode: kc::R, flags: with_cmd(0), emit_cmd_down_before: false }
        );

        let mut finder_list = MockEnv::new(false, AppKind::Finder, false);
        assert_eq!(
            eng.on_key_event(true, kc::RETURN, 0, false, &mut finder_list),
            Action::Rewrite { keycode: kc::O, flags: with_cmd(0), emit_cmd_down_before: false }
        );
        let mut finder_rename = MockEnv::new(false, AppKind::Finder, true);
        assert_eq!(eng.on_key_event(true, kc::RETURN, 0, false, &mut finder_rename), Action::PassThrough);
    }
}
