//! Minimal, zero-dependency FFI bindings to macOS system frameworks.
//!
//! Deliberately avoids Carbon.framework, AppKit, and Foundation to minimize loaded
//! dylibs, dirty pages, and RSS footprint (~2-3 MB). Links only:
//!   CoreFoundation, CoreGraphics, ApplicationServices, IOKit, libSystem.

#![allow(non_upper_case_globals, non_camel_case_types, dead_code)]

use std::ffi::c_void;

// ============================================================================
// CoreFoundation
// ============================================================================

pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFArrayRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFMachPortRef = *const c_void;
pub type CFRunLoopRef = *const c_void;
pub type CFRunLoopSourceRef = *const c_void;
pub type CFNotificationCenterRef = *const c_void;
pub type CFRunLoopMode = CFStringRef;
pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type Boolean = u8;
pub type CFStringEncoding = u32;
pub type CFNumberType = isize;

pub const kCFStringEncodingUTF8: CFStringEncoding = 0x0800_0100;
pub const kCFNumberSInt32Type: CFNumberType = 3;
pub const kCFNumberSInt64Type: CFNumberType = 4;
pub const CFNotificationSuspensionBehaviorDeliverImmediately: CFIndex = 4;

#[repr(C)]
pub struct CFDictionaryKeyCallBacks {
    _private: [u8; 0],
}

#[repr(C)]
pub struct CFDictionaryValueCallBacks {
    _private: [u8; 0],
}

#[repr(C)]
pub struct CFArrayCallBacks {
    _private: [u8; 0],
}

pub type CFNotificationCallback = extern "C" fn(
    center: CFNotificationCenterRef,
    observer: *mut c_void,
    name: CFStringRef,
    object: *const c_void,
    user_info: CFDictionaryRef,
);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFAllocatorDefault: CFAllocatorRef;
    pub static kCFRunLoopCommonModes: CFRunLoopMode;
    pub static kCFBooleanTrue: CFTypeRef;
    pub static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
    pub static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;
    pub static kCFTypeArrayCallBacks: CFArrayCallBacks;

    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    pub fn CFArrayGetTypeID() -> CFTypeID;
    pub fn CFDictionaryGetTypeID() -> CFTypeID;
    pub fn CFStringGetTypeID() -> CFTypeID;

    pub fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: CFIndex,
        encoding: CFStringEncoding,
        is_external_representation: Boolean,
    ) -> CFStringRef;

    pub fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut u8,
        buffer_size: CFIndex,
        encoding: CFStringEncoding,
    ) -> Boolean;

    pub fn CFNumberCreate(
        allocator: CFAllocatorRef,
        the_type: CFNumberType,
        value_ptr: *const c_void,
    ) -> CFNumberRef;

    pub fn CFDictionaryCreate(
        allocator: CFAllocatorRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        num_values: CFIndex,
        key_callbacks: *const CFDictionaryKeyCallBacks,
        value_callbacks: *const CFDictionaryValueCallBacks,
    ) -> CFDictionaryRef;

    pub fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;

    pub fn CFArrayCreate(
        allocator: CFAllocatorRef,
        values: *const CFTypeRef,
        num_values: CFIndex,
        callbacks: *const CFArrayCallBacks,
    ) -> CFArrayRef;

    pub fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    pub fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> CFTypeRef;

    pub fn CFPreferencesCopyAppValue(key: CFStringRef, app_id: CFStringRef) -> CFTypeRef;
    pub fn CFPreferencesAppSynchronize(app_id: CFStringRef) -> Boolean;

    pub fn CFNotificationCenterGetDistributedCenter() -> CFNotificationCenterRef;
    pub fn CFNotificationCenterAddObserver(
        center: CFNotificationCenterRef,
        observer: *const c_void,
        call_back: CFNotificationCallback,
        name: CFStringRef,
        object: *const c_void,
        suspension_behavior: CFIndex,
    );

    pub fn CFMachPortCreateRunLoopSource(
        allocator: CFAllocatorRef,
        port: CFMachPortRef,
        order: CFIndex,
    ) -> CFRunLoopSourceRef;

    pub fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    pub fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFRunLoopMode);
    pub fn CFRunLoopRun();
    pub fn CFRunLoopStop(rl: CFRunLoopRef);
}

#[inline]
pub unsafe fn cf_str(s: &str) -> CFStringRef {
    unsafe {
        CFStringCreateWithBytes(
            kCFAllocatorDefault,
            s.as_ptr(),
            s.len() as CFIndex,
            kCFStringEncodingUTF8,
            0,
        )
    }
}

#[inline]
pub unsafe fn cf_num_i64(v: i64) -> CFNumberRef {
    unsafe {
        CFNumberCreate(
            kCFAllocatorDefault,
            kCFNumberSInt64Type,
            &v as *const i64 as *const c_void,
        )
    }
}

#[inline]
pub unsafe fn cf_num_i32(v: i32) -> CFNumberRef {
    unsafe {
        CFNumberCreate(
            kCFAllocatorDefault,
            kCFNumberSInt32Type,
            &v as *const i32 as *const c_void,
        )
    }
}

// ============================================================================
// CoreGraphics (CGEventTap)
// ============================================================================

pub type CGEventRef = *mut c_void;
pub type CGEventTapProxy = *mut c_void;
pub type CGEventSourceRef = *mut c_void;
pub type CGEventType = u32;
pub type CGEventMask = u64;
pub type CGEventFlags = u64;
pub type CGKeyCode = u16;
pub type CGEventField = u32;

pub const kCGHIDEventTap: u32 = 0;
pub const kCGSessionEventTap: u32 = 1;

pub const kCGHeadInsertEventTap: u32 = 0;
pub const kCGTailAppendEventTap: u32 = 1;

pub const kCGEventTapOptionDefault: u32 = 0;

pub const kCGEventLeftMouseDown: CGEventType = 1;
pub const kCGEventLeftMouseUp: CGEventType = 2;
pub const kCGEventKeyDown: CGEventType = 10;
pub const kCGEventKeyUp: CGEventType = 11;
pub const kCGEventFlagsChanged: CGEventType = 12;
pub const kCGEventTapDisabledByTimeout: CGEventType = 0xFFFF_FFFE;
pub const kCGEventTapDisabledByUserInput: CGEventType = 0xFFFF_FFFF;

pub const kCGEventFlagMaskAlphaShift: CGEventFlags = 0x0001_0000;
pub const kCGEventFlagMaskShift: CGEventFlags = 0x0002_0000;
pub const kCGEventFlagMaskControl: CGEventFlags = 0x0004_0000;
pub const kCGEventFlagMaskAlternate: CGEventFlags = 0x0008_0000;
pub const kCGEventFlagMaskCommand: CGEventFlags = 0x0010_0000;

pub const NX_DEVICELCTLKEYMASK: CGEventFlags = 0x0000_0001;
pub const NX_DEVICELSHIFTKEYMASK: CGEventFlags = 0x0000_0002;
pub const NX_DEVICERSHIFTKEYMASK: CGEventFlags = 0x0000_0004;
pub const NX_DEVICELCMDKEYMASK: CGEventFlags = 0x0000_0008;
pub const NX_DEVICERCMDKEYMASK: CGEventFlags = 0x0000_0010;
pub const NX_DEVICELALTKEYMASK: CGEventFlags = 0x0000_0020;
pub const NX_DEVICERALTKEYMASK: CGEventFlags = 0x0000_0040;
pub const NX_DEVICERCTLKEYMASK: CGEventFlags = 0x0000_2000;

pub const kCGKeyboardEventAutorepeat: CGEventField = 8;
pub const kCGKeyboardEventKeycode: CGEventField = 9;
pub const kCGEventSourceUserData: CGEventField = 42;

pub type CGEventTapCallBack = extern "C" fn(
    proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: CGEventMask,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> CFMachPortRef;

    pub fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    pub fn CGEventTapPostEvent(proxy: CGEventTapProxy, event: CGEventRef);

    pub fn CGEventGetIntegerValueField(event: CGEventRef, field: CGEventField) -> i64;
    pub fn CGEventSetIntegerValueField(event: CGEventRef, field: CGEventField, value: i64);

    pub fn CGEventGetFlags(event: CGEventRef) -> CGEventFlags;
    pub fn CGEventSetFlags(event: CGEventRef, flags: CGEventFlags);

    pub fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: CGKeyCode,
        key_down: bool,
    ) -> CGEventRef;

    pub fn CGEventSetType(event: CGEventRef, event_type: CGEventType);
    pub fn CGEventPost(tap: u32, event: CGEventRef);
}

// ============================================================================
// ApplicationServices (Accessibility / AXUIElement)
// ============================================================================

pub type AXUIElementRef = *const c_void;
pub type AXError = i32;

pub const kAXErrorSuccess: AXError = 0;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub static kAXTrustedCheckOptionPrompt: CFStringRef;

    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;

    pub fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    pub fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout_in_seconds: f32) -> AXError;
    pub fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    pub fn AXUIElementGetPid(element: AXUIElementRef, pid: *mut i32) -> AXError;
}

// ============================================================================
// IOKit (IOHIDEventSystemClient - same API used by `hidutil`)
// ============================================================================

pub type IOHIDEventSystemClientRef = *mut c_void;
pub type IOHIDServiceClientRef = *mut c_void;

pub type IOHIDEventSystemClientDeviceMatchingCallback = extern "C" fn(
    target: *mut c_void,
    refcon: *mut c_void,
    service: IOHIDServiceClientRef,
);

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    pub fn IOHIDEventSystemClientCreateSimpleClient(
        allocator: CFAllocatorRef,
    ) -> IOHIDEventSystemClientRef;

    pub fn IOHIDEventSystemClientCreate(
        allocator: CFAllocatorRef,
    ) -> IOHIDEventSystemClientRef;

    pub fn IOHIDEventSystemClientSetMatching(
        client: IOHIDEventSystemClientRef,
        matching: CFDictionaryRef,
    );

    pub fn IOHIDEventSystemClientCopyServices(client: IOHIDEventSystemClientRef) -> CFArrayRef;

    pub fn IOHIDServiceClientSetProperty(
        service: IOHIDServiceClientRef,
        key: CFStringRef,
        property: CFTypeRef,
    ) -> Boolean;

    pub fn IOHIDEventSystemClientScheduleWithRunLoop(
        client: IOHIDEventSystemClientRef,
        run_loop: CFRunLoopRef,
        run_loop_mode: CFRunLoopMode,
    );

    pub fn IOHIDEventSystemClientRegisterDeviceMatchingCallback(
        client: IOHIDEventSystemClientRef,
        callback: IOHIDEventSystemClientDeviceMatchingCallback,
        target: *mut c_void,
        refcon: *mut c_void,
    );
}

// ============================================================================
// libSystem (libproc + GCD libdispatch + malloc pressure relief + clock)
// ============================================================================

pub type dispatch_queue_t = *mut c_void;
pub type dispatch_time_t = u64;
pub type dispatch_function_t = extern "C" fn(*mut c_void);

pub const DISPATCH_TIME_NOW: dispatch_time_t = 0;
pub const QOS_CLASS_USER_INTERACTIVE: isize = 0x21;
pub const QOS_CLASS_UTILITY: isize = 0x11;
pub const CLOCK_UPTIME_RAW: u32 = 8;

#[link(name = "System")]
unsafe extern "C" {
    pub fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
    pub fn clock_gettime_nsec_np(clock_id: u32) -> u64;

    pub fn dispatch_get_global_queue(identifier: isize, flags: usize) -> dispatch_queue_t;
    pub fn dispatch_async_f(queue: dispatch_queue_t, context: *mut c_void, work: dispatch_function_t);
    pub fn dispatch_after_f(
        when: dispatch_time_t,
        queue: dispatch_queue_t,
        context: *mut c_void,
        work: dispatch_function_t,
    );
    pub fn dispatch_time(when: dispatch_time_t, delta: i64) -> dispatch_time_t;

    pub fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    pub fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    pub fn flock(fd: i32, operation: i32) -> i32;
}

#[inline]
pub fn now_ns() -> u64 {
    unsafe { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
}

/// Ask libmalloc to release unused dirty magazine pages back to the kernel.
#[inline]
pub fn trim_memory() {
    unsafe {
        let _ = malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}
