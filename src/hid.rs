//! Kernel-level HID key mapping for Windows JIS keyboards on macOS.
//!
//! macOS drops JIS-specific USB/Bluetooth HID keys (無変換 0x8B, 変換 0x8A,
//! カタカナ/ひらがな 0x88) before they ever reach CGEventTap. Applying UserKeyMapping
//! via IOKit (the same API `hidutil` uses) remaps them directly in the HID driver layer:
//!   - 無変換 (0x70000008B)          -> 英数 / LANG2 (0x700000091)
//!   - 変換   (0x70000008A)          -> かな / LANG1 (0x700000090)
//!   - カタカナ/ひらがな (0x700000088) -> かな / LANG1 (0x700000090)
//!
//! Works with ANY Windows JIS keyboard (Logicool/Logitech, Razer, Realforce, HHKB,
//! Keychron, FILCO, Elecom, Corsair, etc.) and has zero side effects on Apple keyboards
//! because Apple keyboards never emit HID usages 0x88, 0x8A, or 0x8B.
//!
//! Registers an IOHIDEventSystemClient device-matching callback on the main CFRunLoop
//! so USB replug / Bluetooth reconnect / wake from sleep re-applies automatically.

use std::ffi::c_void;
use std::ptr;

use crate::ffi::*;

const HID_USAGE_PAGE_GENERIC_DESKTOP: i32 = 1;
const HID_USAGE_KEYBOARD: i32 = 6;

const HID_MUHENKAN: i64 = 0x70000008B; // Keyboard International5 (無変換)
const HID_HENKAN: i64 = 0x70000008A; // Keyboard International4 (変換)
const HID_KATAKANA: i64 = 0x700000088; // Keyboard International2 (カタカナ/ひらがな)

const HID_JIS_EISU: i64 = 0x700000091; // Keyboard LANG2 (英数)
const HID_JIS_KANA: i64 = 0x700000090; // Keyboard LANG1 (かな)

const MAPPINGS: &[(i64, i64)] = &[
    (HID_MUHENKAN, HID_JIS_EISU),
    (HID_HENKAN, HID_JIS_KANA),
    (HID_KATAKANA, HID_JIS_KANA),
];

unsafe fn build_user_key_mapping_array() -> CFArrayRef {
    unsafe {
        let src_key = cf_str("HIDKeyboardModifierMappingSrc");
        let dst_key = cf_str("HIDKeyboardModifierMappingDst");

        let mut dicts: [CFTypeRef; 3] = [ptr::null(); 3];
        for (i, &(src, dst)) in MAPPINGS.iter().enumerate() {
            let src_val = cf_num_i64(src);
            let dst_val = cf_num_i64(dst);
            let keys = [src_key as CFTypeRef, dst_key as CFTypeRef];
            let vals = [src_val as CFTypeRef, dst_val as CFTypeRef];
            dicts[i] = CFDictionaryCreate(
                kCFAllocatorDefault,
                keys.as_ptr(),
                vals.as_ptr(),
                2,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            ) as CFTypeRef;
            CFRelease(src_val as CFTypeRef);
            CFRelease(dst_val as CFTypeRef);
        }

        let arr = CFArrayCreate(
            kCFAllocatorDefault,
            dicts.as_ptr(),
            dicts.len() as CFIndex,
            &kCFTypeArrayCallBacks,
        );

        for d in dicts {
            if !d.is_null() {
                CFRelease(d);
            }
        }
        CFRelease(src_key as CFTypeRef);
        CFRelease(dst_key as CFTypeRef);
        arr
    }
}

unsafe fn apply_mapping_to_service(service: IOHIDServiceClientRef) -> bool {
    unsafe {
        if service.is_null() {
            return false;
        }
        let prop_key = cf_str("UserKeyMapping");
        let mapping_arr = build_user_key_mapping_array();
        let ok = IOHIDServiceClientSetProperty(service, prop_key, mapping_arr as CFTypeRef) != 0;
        CFRelease(mapping_arr as CFTypeRef);
        CFRelease(prop_key as CFTypeRef);
        ok
    }
}

/// Builds an IOHID matching dictionary for all HID keyboards (UsagePage=1, Usage=6),
/// or optionally scoped to a specific VendorID/ProductID when provided.
unsafe fn build_keyboard_matching_dict(filter: Option<(i32, i32)>) -> CFDictionaryRef {
    unsafe {
        let k_page = cf_str("PrimaryUsagePage");
        let k_usage = cf_str("PrimaryUsage");
        let v_page = cf_num_i32(HID_USAGE_PAGE_GENERIC_DESKTOP);
        let v_usage = cf_num_i32(HID_USAGE_KEYBOARD);

        let dict = if let Some((vid, pid)) = filter {
            let k_vendor = cf_str("VendorID");
            let k_product = cf_str("ProductID");
            let v_vendor = cf_num_i32(vid);
            let v_product = cf_num_i32(pid);

            let keys = [
                k_page as CFTypeRef,
                k_usage as CFTypeRef,
                k_vendor as CFTypeRef,
                k_product as CFTypeRef,
            ];
            let vals = [
                v_page as CFTypeRef,
                v_usage as CFTypeRef,
                v_vendor as CFTypeRef,
                v_product as CFTypeRef,
            ];
            let d = CFDictionaryCreate(
                kCFAllocatorDefault,
                keys.as_ptr(),
                vals.as_ptr(),
                4,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            CFRelease(k_vendor as CFTypeRef);
            CFRelease(k_product as CFTypeRef);
            CFRelease(v_vendor as CFTypeRef);
            CFRelease(v_product as CFTypeRef);
            d
        } else {
            let keys = [k_page as CFTypeRef, k_usage as CFTypeRef];
            let vals = [v_page as CFTypeRef, v_usage as CFTypeRef];
            CFDictionaryCreate(
                kCFAllocatorDefault,
                keys.as_ptr(),
                vals.as_ptr(),
                2,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            )
        };

        CFRelease(k_page as CFTypeRef);
        CFRelease(k_usage as CFTypeRef);
        CFRelease(v_page as CFTypeRef);
        CFRelease(v_usage as CFTypeRef);
        dict
    }
}

extern "C" fn on_keyboard_device_matched(
    _target: *mut c_void,
    _refcon: *mut c_void,
    service: IOHIDServiceClientRef,
) {
    unsafe {
        let _ = apply_mapping_to_service(service);
    }
}

/// Applies the kernel-level JIS HID mapping to all connected HID keyboards (or a
/// specific `(vendor_id, product_id)` if provided) and registers a hotplug callback
/// on the current CFRunLoop so reconnects and wake-from-sleep re-apply automatically.
pub fn init_jis_hid_mapping(device_filter: Option<(i32, i32)>) -> (IOHIDEventSystemClientRef, usize) {
    unsafe {
        let mut applied = 0usize;

        let client = IOHIDEventSystemClientCreate(kCFAllocatorDefault);
        if client.is_null() {
            let simple = IOHIDEventSystemClientCreateSimpleClient(kCFAllocatorDefault);
            if simple.is_null() {
                return (ptr::null_mut(), 0);
            }
            let matching = build_keyboard_matching_dict(device_filter);
            IOHIDEventSystemClientSetMatching(simple, matching);
            let services = IOHIDEventSystemClientCopyServices(simple);
            if !services.is_null() {
                let count = CFArrayGetCount(services);
                for i in 0..count {
                    let svc = CFArrayGetValueAtIndex(services, i) as IOHIDServiceClientRef;
                    if apply_mapping_to_service(svc) {
                        applied += 1;
                    }
                }
                CFRelease(services as CFTypeRef);
            }
            CFRelease(matching as CFTypeRef);
            return (simple, applied);
        }

        let matching = build_keyboard_matching_dict(device_filter);
        IOHIDEventSystemClientSetMatching(client, matching);

        let services = IOHIDEventSystemClientCopyServices(client);
        if !services.is_null() {
            let count = CFArrayGetCount(services);
            for i in 0..count {
                let svc = CFArrayGetValueAtIndex(services, i) as IOHIDServiceClientRef;
                if apply_mapping_to_service(svc) {
                    applied += 1;
                }
            }
            CFRelease(services as CFTypeRef);
        }

        IOHIDEventSystemClientRegisterDeviceMatchingCallback(
            client,
            on_keyboard_device_matched,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        IOHIDEventSystemClientScheduleWithRunLoop(
            client,
            CFRunLoopGetCurrent(),
            kCFRunLoopCommonModes,
        );

        CFRelease(matching as CFTypeRef);
        (client, applied)
    }
}
