//! Zero-AppKit, non-blocking frontmost application classifier.
//!
//! Key architectural guarantee:
//!   The `CGEventTap` keyboard hot path NEVER performs a synchronous Mach IPC to
//!   determine the frontmost app! It reads `FRONTMOST_APP_KIND: AtomicU8` in ~1 ns.
//!
//!   Whenever an app switch can happen (mouse click, Alt+Tab, Cmd+Tab, Alt+F4, or
//!   periodic staleness), a lock-free coalesced GCD task refreshes the frontmost PID
//!   off-thread with a strict 15 ms `AXUIElementSetMessagingTimeout` cap so a frozen
//!   app can NEVER stall keyboard input or trigger `kCGEventTapDisabledByTimeout`.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU8, AtomicU64, Ordering};

use crate::ffi::*;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    Normal = 0,
    Terminal = 1,
    Browser = 2,
    Finder = 3,
}

impl AppKind {
    #[inline]
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Terminal,
            2 => Self::Browser,
            3 => Self::Finder,
            _ => Self::Normal,
        }
    }
}

const AX_TIMEOUT_SECS: f32 = 0.015; // 15 ms hard cap prevents stalls on frozen apps
const STALE_NS: u64 = 300_000_000; // 300 ms passive staleness check

static SYSTEM_WIDE_AX: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ATTR_FOCUSED_APP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ATTR_FOCUSED_UI: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ATTR_ROLE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

static FRONTMOST_KIND: AtomicU8 = AtomicU8::new(AppKind::Normal as u8);
static CACHED_PID: AtomicI32 = AtomicI32::new(-1);
static LAST_REFRESH_NS: AtomicU64 = AtomicU64::new(0);
static REFRESH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Initializes immutable AX/CFString handles once at process startup and performs
/// an initial synchronous detection before entering the event loop.
pub fn init() -> AppKind {
    unsafe {
        let sys = AXUIElementCreateSystemWide();
        if !sys.is_null() {
            let _ = AXUIElementSetMessagingTimeout(sys, AX_TIMEOUT_SECS);
            SYSTEM_WIDE_AX.store(sys as *mut c_void, Ordering::Release);
        }
        ATTR_FOCUSED_APP.store(cf_str("AXFocusedApplication") as *mut c_void, Ordering::Release);
        ATTR_FOCUSED_UI.store(cf_str("AXFocusedUIElement") as *mut c_void, Ordering::Release);
        ATTR_ROLE.store(cf_str("AXRole") as *mut c_void, Ordering::Release);
    }
    refresh_now_blocking()
}

/// Hot-path read (~1 ns, zero IPC, zero allocations).
/// If cache is older than 300ms, schedules a non-blocking background refresh
/// without waiting for it.
#[inline]
pub fn frontmost_kind_fast() -> AppKind {
    let now = now_ns();
    let last = LAST_REFRESH_NS.load(Ordering::Relaxed);
    if last == 0 || now.saturating_sub(last) > STALE_NS {
        schedule_refresh(0);
    }
    AppKind::from_u8(FRONTMOST_KIND.load(Ordering::Acquire))
}

/// Schedules a lock-free coalesced background refresh on GCD's built-in
/// user-interactive queue (`delay_ms == 0` runs immediately; `delay_ms > 0`
/// runs after macOS finishes animating/activating an app switch).
#[inline]
pub fn schedule_refresh(delay_ms: u64) {
    unsafe {
        let q = dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0);
        if delay_ms == 0 {
            if REFRESH_IN_FLIGHT
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                dispatch_async_f(q, ptr::null_mut(), bg_refresh_immediate);
            }
        } else {
            let when = dispatch_time(DISPATCH_TIME_NOW, (delay_ms as i64) * 1_000_000);
            dispatch_after_f(when, q, ptr::null_mut(), bg_refresh_delayed);
        }
    }
}

extern "C" fn bg_refresh_immediate(_ctx: *mut c_void) {
    let _ = refresh_now_blocking();
    REFRESH_IN_FLIGHT.store(false, Ordering::Release);
}

extern "C" fn bg_refresh_delayed(_ctx: *mut c_void) {
    let _ = refresh_now_blocking();
}

pub fn refresh_now_blocking() -> AppKind {
    LAST_REFRESH_NS.store(now_ns(), Ordering::Relaxed);
    let sys = SYSTEM_WIDE_AX.load(Ordering::Acquire) as AXUIElementRef;
    let attr = ATTR_FOCUSED_APP.load(Ordering::Acquire) as CFStringRef;
    if sys.is_null() || attr.is_null() {
        return AppKind::from_u8(FRONTMOST_KIND.load(Ordering::Acquire));
    }

    unsafe {
        let mut focused_app: CFTypeRef = ptr::null();
        let err = AXUIElementCopyAttributeValue(sys, attr, &mut focused_app);
        if err != kAXErrorSuccess || focused_app.is_null() {
            return AppKind::from_u8(FRONTMOST_KIND.load(Ordering::Acquire));
        }

        let mut pid: i32 = 0;
        let pid_err = AXUIElementGetPid(focused_app as AXUIElementRef, &mut pid);
        CFRelease(focused_app);

        if pid_err != kAXErrorSuccess || pid <= 0 {
            return AppKind::from_u8(FRONTMOST_KIND.load(Ordering::Acquire));
        }

        if pid == CACHED_PID.load(Ordering::Relaxed) {
            return AppKind::from_u8(FRONTMOST_KIND.load(Ordering::Acquire));
        }

        let kind = classify_pid(pid);
        CACHED_PID.store(pid, Ordering::Relaxed);
        FRONTMOST_KIND.store(kind as u8, Ordering::Release);
        kind
    }
}

/// Checks if Finder's focused UI element is a text input (rename field / search bar).
/// Only ever invoked when `FRONTMOST_KIND == Finder` and user presses F2/Return/Delete.
/// Timeout-capped at 15ms so it can never stall keyboard input.
pub fn is_focused_text_input() -> bool {
    let sys = SYSTEM_WIDE_AX.load(Ordering::Acquire) as AXUIElementRef;
    let attr_ui = ATTR_FOCUSED_UI.load(Ordering::Acquire) as CFStringRef;
    let attr_role = ATTR_ROLE.load(Ordering::Acquire) as CFStringRef;
    if sys.is_null() || attr_ui.is_null() || attr_role.is_null() {
        return false;
    }

    unsafe {
        let mut focused_ui: CFTypeRef = ptr::null();
        if AXUIElementCopyAttributeValue(sys, attr_ui, &mut focused_ui) != kAXErrorSuccess
            || focused_ui.is_null()
        {
            return false;
        }

        let _ = AXUIElementSetMessagingTimeout(focused_ui as AXUIElementRef, AX_TIMEOUT_SECS);
        let mut role_val: CFTypeRef = ptr::null();
        let err = AXUIElementCopyAttributeValue(
            focused_ui as AXUIElementRef,
            attr_role,
            &mut role_val,
        );
        CFRelease(focused_ui);

        if err != kAXErrorSuccess || role_val.is_null() {
            return false;
        }

        let mut buf = [0u8; 48];
        let ok = CFStringGetCString(
            role_val as CFStringRef,
            buf.as_mut_ptr(),
            buf.len() as CFIndex,
            kCFStringEncodingUTF8,
        ) != 0;
        CFRelease(role_val);

        if !ok {
            return false;
        }

        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        matches!(
            &buf[..len],
            b"AXTextField" | b"AXTextArea" | b"AXComboBox" | b"AXSearchField"
        )
    }
}

fn classify_pid(pid: i32) -> AppKind {
    let mut path_buf = [0u8; 512];
    let len = unsafe {
        proc_pidpath(
            pid,
            path_buf.as_mut_ptr() as *mut c_void,
            path_buf.len() as u32,
        )
    };
    if len <= 0 {
        return AppKind::Normal;
    }
    let path = &path_buf[..(len as usize).min(path_buf.len())];
    classify_path(path)
}

pub fn classify_path(path: &[u8]) -> AppKind {
    if contains_bytes(path, b"/Finder.app/") {
        return AppKind::Finder;
    }

    const TERMINALS: &[&[u8]] = &[
        b"/Terminal.app/",
        b"/iTerm.app/",
        b"/iTerm2.app/",
        b"/Warp.app/",
        b"/Alacritty.app/",
        b"/kitty.app/",
        b"/Ghostty.app/",
        b"/WezTerm.app/",
        b"/Hyper.app/",
        b"/Tabby.app/",
        b"/Rio.app/",
    ];
    for t in TERMINALS {
        if contains_bytes(path, t) {
            return AppKind::Terminal;
        }
    }

    const BROWSERS: &[&[u8]] = &[
        b"/Brave Browser.app/",
        b"/Google Chrome.app/",
        b"/Safari.app/",
        b"/Arc.app/",
        b"/Firefox.app/",
        b"/Microsoft Edge.app/",
        b"/Vivaldi.app/",
        b"/Opera.app/",
        b"/Zen.app/",
        b"/Zen Browser.app/",
        b"/Chromium.app/",
    ];
    for b in BROWSERS {
        if contains_bytes(path, b) {
            return AppKind::Browser;
        }
    }

    AppKind::Normal
}

#[inline]
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_path() {
        assert_eq!(
            classify_path(b"/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder"),
            AppKind::Finder
        );
        assert_eq!(
            classify_path(b"/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal"),
            AppKind::Terminal
        );
        assert_eq!(
            classify_path(b"/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            AppKind::Browser
        );
        assert_eq!(
            classify_path(b"/Applications/T3 Code (Beta).app/Contents/MacOS/T3 Code (Beta)"),
            AppKind::Normal
        );
    }
}
