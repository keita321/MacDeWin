//! MacDeWin — Ultra-lightweight, zero-dependency, zero-IPC-hotpath Rust
//! Windows JIS keyboard bridge for macOS.
//!
//! Architecture highlights:
//!   - ZERO external crates, ZERO Carbon.framework, ZERO AppKit/Foundation
//!   - Hot-path keystroke processing: ~100 ns, 0 heap allocations, 0 Mach IPC calls
//!   - IME state synced via cfprefsd + distributed notification + direct Eisu/Kana hooks
//!   - Frontmost app classified off-thread via libdispatch with 15ms AX timeout cap
//!   - Strict FIFO synthetic Cmd injection via CGEventTapPostEvent for glitch-free Alt+Tab
//!   - Kernel-level HID mapping (無変換/変換/カタカナ) with USB hotplug auto-recovery
//!   - Post-init libmalloc page reclamation (`malloc_zone_pressure_relief`)

mod app_detect;
mod ffi;
mod hid;
mod ime;
mod remap;

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::thread;
use std::time::Duration;

use app_detect::AppKind;
use ffi::*;
use remap::{Action, EnvQuery, RemapEngine, kc, strip_ctl, with_cmd};

static MAIN_RUNLOOP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TAP_PORT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static INSPECT_MODE: AtomicBool = AtomicBool::new(false);

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

struct LiveEnv;

impl EnvQuery for LiveEnv {
    #[inline]
    fn toggle_japanese_ime(&mut self) -> bool {
        ime::toggle_japanese_cached()
    }
    #[inline]
    fn set_japanese_ime(&mut self, is_ja: bool) {
        ime::set_japanese_cached(is_ja);
    }
    #[inline]
    fn frontmost_app(&mut self) -> AppKind {
        app_detect::frontmost_kind_fast()
    }
    #[inline]
    fn is_focused_text_input(&mut self) -> bool {
        app_detect::is_focused_text_input()
    }
    #[inline]
    fn note_app_switch(&mut self) {
        app_detect::schedule_refresh(0);
        app_detect::schedule_refresh(60);
    }
}

struct AppState {
    engine: RemapEngine,
    ctrl_click_remapped: bool,
}

/// Injects a synthetic Left-Command FlagsChanged event directly at the current
/// position in the tap stream (`CGEventTapPostEvent`), guaranteeing strict FIFO
/// ordering BEFORE the returned event and never re-entering our callback.
#[inline]
unsafe fn post_tap_cmd_flags(proxy: CGEventTapProxy, down: bool, base_flags: CGEventFlags) {
    unsafe {
        let ev = CGEventCreateKeyboardEvent(ptr::null_mut(), kc::LEFT_CMD, down);
        if ev.is_null() {
            return;
        }
        CGEventSetType(ev, kCGEventFlagsChanged);
        let flags = if down {
            with_cmd(base_flags)
        } else {
            base_flags & !(kCGEventFlagMaskCommand | NX_DEVICELCMDKEYMASK | NX_DEVICERCMDKEYMASK)
        };
        CGEventSetFlags(ev, flags);
        if !proxy.is_null() {
            CGEventTapPostEvent(proxy, ev);
        } else {
            CGEventPost(kCGHIDEventTap, ev);
        }
        CFRelease(ev as CFTypeRef);
    }
}

extern "C" fn event_tap_callback(
    proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef {
    unsafe {
        // Auto-recover immediately if macOS temporarily disables the tap
        if event_type == kCGEventTapDisabledByTimeout
            || event_type == kCGEventTapDisabledByUserInput
        {
            let port = TAP_PORT.load(Ordering::Relaxed);
            if !port.is_null() {
                CGEventTapEnable(port as CFMachPortRef, true);
            }
            return event;
        }

        let state = &mut *(user_info as *mut AppState);
        let flags = CGEventGetFlags(event);

        // ====================================================================
        // KeyDown / KeyUp (most frequent path — put first for branch prediction)
        // ====================================================================
        if event_type == kCGEventKeyDown || event_type == kCGEventKeyUp {
            let is_down = event_type == kCGEventKeyDown;
            let keycode = CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) as u16;
            let autorepeat =
                is_down && CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat) != 0;

            if INSPECT_MODE.load(Ordering::Relaxed) && is_down {
                eprintln!(
                    "[inspect] KeyDown kc={} flags=0x{:x} repeat={} ja={} app={:?}",
                    keycode,
                    flags,
                    autorepeat,
                    ime::is_japanese_cached(),
                    app_detect::frontmost_kind_fast()
                );
            }

            // Refresh frontmost app asynchronously after Cmd+Tab
            if is_down && keycode == kc::TAB && (flags & kCGEventFlagMaskCommand) != 0 {
                app_detect::schedule_refresh(40);
            }

            let mut env = LiveEnv;
            let action = state
                .engine
                .on_key_event(is_down, keycode, flags, autorepeat, &mut env);

            return match action {
                Action::PassThrough => event,
                Action::Suppress => ptr::null_mut(),
                Action::Rewrite {
                    keycode: new_kc,
                    flags: new_flags,
                    emit_cmd_down_before,
                } => {
                    if emit_cmd_down_before {
                        post_tap_cmd_flags(
                            proxy,
                            true,
                            flags
                                & !(kCGEventFlagMaskAlternate
                                    | NX_DEVICELALTKEYMASK
                                    | NX_DEVICERALTKEYMASK),
                        );
                    }
                    if new_kc != keycode {
                        CGEventSetIntegerValueField(event, kCGKeyboardEventKeycode, new_kc as i64);
                    }
                    if new_flags != flags {
                        CGEventSetFlags(event, new_flags);
                    }
                    event
                }
                Action::ReleaseSyntheticCmd => {
                    post_tap_cmd_flags(proxy, false, flags);
                    event
                }
            };
        }

        // ====================================================================
        // FlagsChanged (Alt+Tab release)
        // ====================================================================
        if event_type == kCGEventFlagsChanged {
            if state.engine.on_flags_changed(flags) == Action::ReleaseSyntheticCmd {
                post_tap_cmd_flags(proxy, false, flags);
                // Refresh frontmost app immediately + after Dock finishes switching
                app_detect::schedule_refresh(0);
                app_detect::schedule_refresh(50);
            }
            return event;
        }

        // ====================================================================
        // Mouse click: async app refresh + Ctrl+Click -> Cmd+Click in Browser/Finder
        // ====================================================================
        if event_type == kCGEventLeftMouseDown {
            app_detect::schedule_refresh(0);
            app_detect::schedule_refresh(40);
            let has_ctl = (flags & kCGEventFlagMaskControl) != 0;
            let has_cmd = (flags & kCGEventFlagMaskCommand) != 0;
            let has_opt = (flags & kCGEventFlagMaskAlternate) != 0;
            if has_ctl && !has_cmd && !has_opt {
                let kind = app_detect::frontmost_kind_fast();
                if kind == AppKind::Browser || kind == AppKind::Finder {
                    state.ctrl_click_remapped = true;
                    CGEventSetFlags(event, with_cmd(strip_ctl(flags)));
                }
            }
            return event;
        }

        if event_type == kCGEventLeftMouseUp {
            if state.ctrl_click_remapped {
                state.ctrl_click_remapped = false;
                CGEventSetFlags(event, with_cmd(strip_ctl(flags)));
            }
            return event;
        }

        event
    }
}

extern "C" fn handle_signal(_sig: i32) {
    let rl = MAIN_RUNLOOP.load(Ordering::Relaxed);
    if !rl.is_null() {
        unsafe {
            CFRunLoopStop(rl as CFRunLoopRef);
        }
    }
}

extern "C" fn bg_trim_memory(_ctx: *mut c_void) {
    trim_memory();
}

fn acquire_single_instance_lock() -> Option<std::fs::File> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open("/tmp/macdewin.lock")
        .ok()?;
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if rc == 0 { Some(file) } else { None }
}

fn ensure_accessibility_trusted(prompt: bool) {
    unsafe {
        if AXIsProcessTrusted() {
            return;
        }
        if prompt {
            let keys = [kAXTrustedCheckOptionPrompt as CFTypeRef];
            let vals = [kCFBooleanTrue];
            let opts = CFDictionaryCreate(
                kCFAllocatorDefault,
                keys.as_ptr(),
                vals.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let _ = AXIsProcessTrustedWithOptions(opts);
            CFRelease(opts as CFTypeRef);
        }
        eprintln!(
            "MacDeWin: Accessibility permission required. Waiting for approval in System Settings -> Privacy & Security -> Accessibility..."
        );
        while !AXIsProcessTrusted() {
            thread::sleep(Duration::from_secs(1));
        }
        eprintln!("MacDeWin: Accessibility permission granted.");
    }
}

fn run_bench() {
    struct BenchEnv {
        ja: bool,
    }
    impl EnvQuery for BenchEnv {
        #[inline]
        fn toggle_japanese_ime(&mut self) -> bool {
            let w = self.ja;
            self.ja = !w;
            w
        }
        #[inline]
        fn set_japanese_ime(&mut self, v: bool) {
            self.ja = v;
        }
        #[inline]
        fn frontmost_app(&mut self) -> AppKind {
            AppKind::Normal
        }
        #[inline]
        fn is_focused_text_input(&mut self) -> bool {
            false
        }
        #[inline]
        fn note_app_switch(&mut self) {}
    }

    const N: u64 = 1_000_000;
    let mut eng = RemapEngine::new();
    let mut env = BenchEnv { ja: false };
    let ctl = kCGEventFlagMaskControl | NX_DEVICELCTLKEYMASK;

    let t0 = now_ns();
    for _ in 0..N {
        let act = eng.on_key_event(
            std::hint::black_box(true),
            std::hint::black_box(kc::A),
            std::hint::black_box(0),
            false,
            &mut env,
        );
        std::hint::black_box(act);
    }
    let plain_ns = now_ns() - t0;

    let t1 = now_ns();
    for _ in 0..N {
        let a = eng.on_key_event(
            std::hint::black_box(true),
            std::hint::black_box(kc::C),
            std::hint::black_box(ctl),
            false,
            &mut env,
        );
        std::hint::black_box(a);
        let b = eng.on_key_event(
            std::hint::black_box(false),
            std::hint::black_box(kc::C),
            std::hint::black_box(0),
            false,
            &mut env,
        );
        std::hint::black_box(b);
    }
    let ctrl_c_ns = now_ns() - t1;

    let t2 = now_ns();
    for _ in 0..N {
        let a = eng.on_key_event(
            std::hint::black_box(true),
            std::hint::black_box(kc::GRAVE_HANKAKU),
            std::hint::black_box(0),
            false,
            &mut env,
        );
        std::hint::black_box(a);
        let b = eng.on_key_event(
            std::hint::black_box(false),
            std::hint::black_box(kc::GRAVE_HANKAKU),
            std::hint::black_box(0),
            false,
            &mut env,
        );
        std::hint::black_box(b);
    }
    let hankaku_ns = now_ns() - t2;

    println!(
        "Benchmark ({} iterations, black_box):\n  Plain keystroke:     {:.2} ns/op\n  Ctrl+C (down+up):    {:.2} ns/pair\n  半角/全角 (down+up): {:.2} ns/pair",
        N,
        plain_ns as f64 / N as f64,
        ctrl_c_ns as f64 / N as f64,
        hankaku_ns as f64 / N as f64
    );
}

fn main() {
    let mut hid_only = false;
    let mut no_prompt = false;

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--inspect" => INSPECT_MODE.store(true, Ordering::Relaxed),
            "--hid-only" => hid_only = true,
            "--no-prompt" => no_prompt = true,
            "--bench" => {
                run_bench();
                return;
            }
            "--status" => {
                let trusted = unsafe { AXIsProcessTrusted() };
                let ja = ime::sync_from_preferences();
                let app = app_detect::init();
                println!("MacDeWin v{}", env!("CARGO_PKG_VERSION"));
                println!("  Accessibility trusted: {}", trusted);
                println!("  Japanese IME active:   {}", ja);
                println!("  Frontmost app kind:    {:?}", app);
                return;
            }
            "--help" | "-h" => {
                println!(
                    "MacDeWin v{} — Ultra-lightweight Windows JIS keyboard bridge for macOS",
                    env!("CARGO_PKG_VERSION")
                );
                println!("Options: --inspect | --hid-only | --no-prompt | --status | --bench");
                return;
            }
            _ => {}
        }
    }

    // 1. Apply kernel-level JIS HID mapping (無変換->英数, 変換/カタカナ->かな) to all
    //    connected keyboards + attach hotplug watcher for USB/Bluetooth reconnects.
    let (_hid_client, hid_count) = hid::init_jis_hid_mapping(None);
    eprintln!(
        "MacDeWin: Applied JIS HID mapping to {} keyboard service(s).",
        hid_count
    );
    if hid_only {
        return;
    }

    // 2. Single-instance lock
    let _instance_lock = match acquire_single_instance_lock() {
        Some(f) => f,
        None => {
            eprintln!("MacDeWin: Another instance is already running. Exiting.");
            return;
        }
    };

    // 3. Ensure Accessibility permission
    ensure_accessibility_trusted(!no_prompt);

    // 4. Initialize zero-IPC IME observer & background app classifier
    let init_ja = ime::init_observer();
    let init_app = app_detect::init();

    // 5. Install clean signal handlers
    unsafe {
        signal(SIGINT, handle_signal);
        signal(SIGTERM, handle_signal);
    }

    // 6. Stack-allocated state (zero heap allocation!)
    let mut state = AppState {
        engine: RemapEngine::new(),
        ctrl_click_remapped: false,
    };
    let state_ptr = &mut state as *mut AppState as *mut c_void;

    let mask: CGEventMask = (1u64 << kCGEventKeyDown)
        | (1u64 << kCGEventKeyUp)
        | (1u64 << kCGEventFlagsChanged)
        | (1u64 << kCGEventLeftMouseDown)
        | (1u64 << kCGEventLeftMouseUp);

    unsafe {
        let mut tap = CGEventTapCreate(
            kCGHIDEventTap,
            kCGTailAppendEventTap,
            kCGEventTapOptionDefault,
            mask,
            event_tap_callback,
            state_ptr,
        );
        if tap.is_null() {
            tap = CGEventTapCreate(
                kCGSessionEventTap,
                kCGTailAppendEventTap,
                kCGEventTapOptionDefault,
                mask,
                event_tap_callback,
                state_ptr,
            );
        }
        if tap.is_null() {
            eprintln!("MacDeWin: Failed to create CGEventTap; exiting for launchd retry.");
            std::process::exit(1);
        }

        TAP_PORT.store(tap as *mut c_void, Ordering::Relaxed);
        let runloop_source = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, tap, 0);
        let runloop = CFRunLoopGetCurrent();
        MAIN_RUNLOOP.store(runloop as *mut c_void, Ordering::Relaxed);

        CFRunLoopAddSource(runloop, runloop_source, kCFRunLoopCommonModes);
        CGEventTapEnable(tap, true);

        // Reclaim startup transient malloc pages immediately and again after 3s
        trim_memory();
        let q = dispatch_get_global_queue(QOS_CLASS_UTILITY, 0);
        dispatch_after_f(
            dispatch_time(DISPATCH_TIME_NOW, 3_000_000_000),
            q,
            ptr::null_mut(),
            bg_trim_memory,
        );

        eprintln!(
            "MacDeWin v{}: Active (PID {}, ja={}, app={:?}).",
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            init_ja,
            init_app
        );
        CFRunLoopRun();

        if state.engine.alt_tab_active {
            post_tap_cmd_flags(ptr::null_mut(), false, 0);
        }

        CGEventTapEnable(tap, false);
        CFRelease(runloop_source as CFTypeRef);
        CFRelease(tap as CFTypeRef);
        if !_hid_client.is_null() {
            CFRelease(_hid_client as CFTypeRef);
        }
    }
}
