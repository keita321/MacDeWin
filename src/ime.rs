//! Zero-Carbon, zero-hotpath-IPC Japanese IME tracker.
//!
//! Eliminates linking Carbon.framework / HIToolbox.framework completely!
//! Instead:
//!   1. Reads `AppleSelectedInputSources` from `com.apple.HIToolbox` via
//!      `CFPreferencesCopyAppValue` (backed by cfprefsd shared memory).
//!   2. Subscribes to `com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged`
//!      on the distributed notification center so menu-bar/OS switches update
//!      `IS_JAPANESE_IME` asynchronously off the keystroke path.
//!   3. On keystrokes (`半角/全角`, `無変換`, `変換`), reads/updates `IS_JAPANESE_IME`
//!      via a single atomic instruction (~1 ns, zero IPC, zero race on rapid double-tap).

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ffi::*;

static IS_JAPANESE_IME: AtomicBool = AtomicBool::new(false);

/// Hot-path read: single atomic load (~1 ns, zero syscalls).
#[inline]
pub fn is_japanese_cached() -> bool {
    IS_JAPANESE_IME.load(Ordering::Acquire)
}

/// Hot-path write: called when 無変換 (102) or 変換/カタカナ (104) is pressed.
#[inline]
pub fn set_japanese_cached(is_ja: bool) {
    IS_JAPANESE_IME.store(is_ja, Ordering::Release);
}

/// Optimistically toggles and returns the PREVIOUS state (true = was Japanese).
#[inline]
pub fn toggle_japanese_cached() -> bool {
    let was_ja = IS_JAPANESE_IME.load(Ordering::Acquire);
    IS_JAPANESE_IME.store(!was_ja, Ordering::Release);
    was_ja
}

/// Reads the live input source state from `com.apple.HIToolbox` via cfprefsd
/// and updates `IS_JAPANESE_IME`. Safe to call on startup and from notifications.
pub fn sync_from_preferences() -> bool {
    let is_ja = query_hitoolbox_prefs_is_japanese();
    IS_JAPANESE_IME.store(is_ja, Ordering::Release);
    is_ja
}

/// Subscribes to macOS's distributed input-source change notification on the
/// current CFRunLoop and performs the initial sync.
pub fn init_observer() -> bool {
    let initial = sync_from_preferences();
    unsafe {
        let center = CFNotificationCenterGetDistributedCenter();
        if !center.is_null() {
            let name = cf_str("com.apple.Carbon.TISNotifySelectedKeyboardInputSourceChanged");
            CFNotificationCenterAddObserver(
                center,
                ptr::null(),
                on_input_source_changed,
                name,
                ptr::null(),
                CFNotificationSuspensionBehaviorDeliverImmediately,
            );
            CFRelease(name as CFTypeRef);
        }
    }
    initial
}

extern "C" fn on_input_source_changed(
    _center: CFNotificationCenterRef,
    _observer: *mut c_void,
    _name: CFStringRef,
    _object: *const c_void,
    _user_info: CFDictionaryRef,
) {
    let _ = sync_from_preferences();
}

fn query_hitoolbox_prefs_is_japanese() -> bool {
    unsafe {
        let app_id = cf_str("com.apple.HIToolbox");
        let _ = CFPreferencesAppSynchronize(app_id);
        let key = cf_str("AppleSelectedInputSources");
        let val = CFPreferencesCopyAppValue(key, app_id);
        CFRelease(key as CFTypeRef);
        CFRelease(app_id as CFTypeRef);

        if val.is_null() {
            return false;
        }

        let mut is_ja = false;
        if CFGetTypeID(val) == CFArrayGetTypeID() {
            let arr = val as CFArrayRef;
            let count = CFArrayGetCount(arr);
            let k_input_mode = cf_str("Input Mode");
            let k_bundle_id = cf_str("Bundle ID");
            let mut buf = [0u8; 256];

            for i in 0..count {
                let item = CFArrayGetValueAtIndex(arr, i);
                if item.is_null() || CFGetTypeID(item) != CFDictionaryGetTypeID() {
                    continue;
                }
                let dict = item as CFDictionaryRef;

                // Prefer "Input Mode" (e.g. "com.apple.inputmethod.Japanese")
                let mode = CFDictionaryGetValue(dict, k_input_mode as CFTypeRef);
                if !mode.is_null() && CFGetTypeID(mode) == CFStringGetTypeID() {
                    if CFStringGetCString(
                        mode as CFStringRef,
                        buf.as_mut_ptr(),
                        buf.len() as CFIndex,
                        kCFStringEncodingUTF8,
                    ) != 0
                    {
                        let s = cstr_bytes(&buf);
                        if (contains_bytes(s, b"Japanese")
                            || contains_bytes(s, b"Hiragana")
                            || contains_bytes(s, b"Katakana"))
                            && !contains_bytes(s, b"Roman")
                            && !contains_bytes(s, b"ASCII")
                        {
                            is_ja = true;
                            break;
                        }
                    }
                }

                // Fallback: check "Bundle ID" for 3rd-party IMEs (ATOK, Google Japanese, AquaSKK)
                let bundle = CFDictionaryGetValue(dict, k_bundle_id as CFTypeRef);
                if !bundle.is_null() && CFGetTypeID(bundle) == CFStringGetTypeID() {
                    if CFStringGetCString(
                        bundle as CFStringRef,
                        buf.as_mut_ptr(),
                        buf.len() as CFIndex,
                        kCFStringEncodingUTF8,
                    ) != 0
                    {
                        let s = cstr_bytes(&buf);
                        if (contains_bytes(s, b"Japanese")
                            || contains_bytes(s, b"ATOK")
                            || contains_bytes(s, b"SKK"))
                            && !contains_bytes(s, b"Roman")
                            && !contains_bytes(s, b"ASCII")
                            && !contains_bytes(s, b"ABC")
                        {
                            // Only treat Bundle ID alone as Japanese if Input Mode wasn't Roman
                            if mode.is_null() {
                                is_ja = true;
                                break;
                            }
                        }
                    }
                }
            }

            CFRelease(k_input_mode as CFTypeRef);
            CFRelease(k_bundle_id as CFTypeRef);
        }

        CFRelease(val);
        is_ja
    }
}

#[inline]
fn cstr_bytes(buf: &[u8]) -> &[u8] {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..len]
}

#[inline]
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}
