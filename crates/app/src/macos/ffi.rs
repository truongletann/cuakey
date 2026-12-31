//! Khai báo FFI tối giản tới các framework hệ thống macOS (0 dependency Cargo ngoài).
//!
//! Mọi lệnh gọi Objective-C đều đi qua các wrapper `msg_send_*` có chữ ký tường minh
//! (không bao giờ gọi `objc_msgSend` dạng variadic) để đúng ABI trên cả `aarch64-apple-darwin`
//! và `x86_64-apple-darwin`.

#![allow(
    dead_code,
    non_camel_case_types,
    non_upper_case_globals,
    clippy::upper_case_acronyms
)]

use std::ffi::{CStr, c_char, c_void};
use std::mem::{ManuallyDrop, transmute};
use std::ptr::{null, null_mut};

// ============================================================================
// Kiểu cơ bản (macOS LP64: giống nhau trên arm64 và x86_64)
// ============================================================================

pub type Boolean = u8;
pub type UniChar = u16;
pub type UniCharCount = usize;

pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type CFTypeRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFStringEncoding = u32;
pub type CFBooleanRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFNumberType = CFIndex;
pub type CFRunLoopRef = *mut c_void;
pub type CFRunLoopMode = CFStringRef;
pub type CFRunLoopSourceRef = *mut c_void;
pub type CFRunLoopTimerRef = *mut c_void;
pub type CFMachPortRef = *mut c_void;
pub type CFAbsoluteTime = f64;
pub type CFTimeInterval = f64;

pub type CGFloat = f64;
pub type CGKeyCode = u16;
pub type CGEventFlags = u64;
pub type CGEventType = u32;
pub type CGEventMask = u64;
pub type CGEventTapLocation = u32;
pub type CGEventTapPlacement = u32;
pub type CGEventTapOptions = u32;
pub type CGEventField = u32;
pub type CGEventSourceStateID = i32;
pub type CGEventRef = *mut c_void;
pub type CGEventSourceRef = *mut c_void;
pub type CGEventTapProxy = *mut c_void;
pub type CGColorSpaceRef = *mut c_void;
pub type CGContextRef = *mut c_void;
pub type CGImageRef = *mut c_void;
pub type CGLineCap = i32;
pub type CGLineJoin = i32;

pub type AXUIElementRef = *const c_void;
pub type AXValueRef = *const c_void;
pub type AXError = i32;
pub type AXValueType = u32;

pub type Id = *mut c_void;
pub type id = Id;
pub type Class = *mut c_void;
pub type Sel = *mut c_void;
pub type SEL = Sel;
pub type Imp = *const c_void;
pub type IMP = Imp;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGPoint {
    pub x: CGFloat,
    pub y: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGSize {
    pub width: CGFloat,
    pub height: CGFloat,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

pub type NSPoint = CGPoint;
pub type NSSize = CGSize;
pub type NSRect = CGRect;

pub type CFRunLoopTimerCallBack = unsafe extern "C" fn(timer: CFRunLoopTimerRef, info: *mut c_void);

#[repr(C)]
pub struct CFRunLoopTimerContext {
    pub version: CFIndex,
    pub info: *mut c_void,
    pub retain: Option<unsafe extern "C" fn(info: *const c_void) -> *const c_void>,
    pub release: Option<unsafe extern "C" fn(info: *const c_void)>,
    pub copy_description: Option<unsafe extern "C" fn(info: *const c_void) -> CFStringRef>,
}

impl Default for CFRunLoopTimerContext {
    fn default() -> Self {
        Self {
            version: 0,
            info: null_mut(),
            retain: None,
            release: None,
            copy_description: None,
        }
    }
}

pub type CGEventTapCallBack = unsafe extern "C" fn(
    proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef;

// ============================================================================
// Hằng số Apple SDK & POSIX (Darwin)
// ============================================================================

// CoreFoundation
pub const kCFStringEncodingUTF8: CFStringEncoding = 0x0800_0100;
pub const kCFStringEncodingUTF16: CFStringEncoding = 0x0100;
pub const kCFNumberSInt32Type: CFNumberType = 3;
pub const kCFNumberSInt64Type: CFNumberType = 4;
pub const kCFNumberFloat64Type: CFNumberType = 6;

// CoreGraphics: CGEventType
pub const kCGEventNull: CGEventType = 0;
pub const kCGEventLeftMouseDown: CGEventType = 1;
pub const kCGEventLeftMouseUp: CGEventType = 2;
pub const kCGEventRightMouseDown: CGEventType = 3;
pub const kCGEventRightMouseUp: CGEventType = 4;
pub const kCGEventKeyDown: CGEventType = 10;
pub const kCGEventKeyUp: CGEventType = 11;
pub const kCGEventFlagsChanged: CGEventType = 12;
pub const kCGEventOtherMouseDown: CGEventType = 25;
pub const kCGEventOtherMouseUp: CGEventType = 26;
pub const kCGEventTapDisabledByTimeout: CGEventType = 0xFFFF_FFFE;
pub const kCGEventTapDisabledByUserInput: CGEventType = 0xFFFF_FFFF;

pub const fn event_mask_bit(event_type: CGEventType) -> CGEventMask {
    1u64 << event_type
}

// CoreGraphics: CGEventFlags
pub const kCGEventFlagMaskAlphaShift: CGEventFlags = 0x0001_0000;
pub const kCGEventFlagMaskShift: CGEventFlags = 0x0002_0000;
pub const kCGEventFlagMaskControl: CGEventFlags = 0x0004_0000;
pub const kCGEventFlagMaskAlternate: CGEventFlags = 0x0008_0000;
pub const kCGEventFlagMaskCommand: CGEventFlags = 0x0010_0000;
pub const kCGEventFlagMaskSecondaryFn: CGEventFlags = 0x0080_0000;

// CoreGraphics: CGEventTap
pub const kCGHIDEventTap: CGEventTapLocation = 0;
pub const kCGSessionEventTap: CGEventTapLocation = 1;
pub const kCGAnnotatedSessionEventTap: CGEventTapLocation = 2;
pub const kCGHeadInsertEventTap: CGEventTapPlacement = 0;
pub const kCGTailAppendEventTap: CGEventTapPlacement = 1;
pub const kCGEventTapOptionDefault: CGEventTapOptions = 0x0000_0000;
pub const kCGEventTapOptionListenOnly: CGEventTapOptions = 0x0000_0001;

// CoreGraphics: CGEventField
pub const kCGKeyboardEventAutorepeat: CGEventField = 8;
pub const kCGKeyboardEventKeycode: CGEventField = 9;
pub const kCGEventSourceUnixProcessID: CGEventField = 41;
pub const kCGEventSourceUserData: CGEventField = 42;

// CoreGraphics: CGEventSourceStateID
pub const kCGEventSourceStatePrivate: CGEventSourceStateID = -1;
pub const kCGEventSourceStateCombinedSessionState: CGEventSourceStateID = 0;
pub const kCGEventSourceStateHIDSystemState: CGEventSourceStateID = 1;

// CoreGraphics: Bitmap / Drawing
pub const kCGImageAlphaPremultipliedLast: u32 = 1;
pub const kCGBitmapByteOrderDefault: u32 = 0;
pub const kCGLineCapRound: CGLineCap = 1;
pub const kCGLineJoinRound: CGLineJoin = 1;

// ApplicationServices: Accessibility
pub const kAXErrorSuccess: AXError = 0;
pub const kAXValueTypeCFRange: AXValueType = 4;

// Foundation / AppKit
pub const NSUTF8StringEncoding: usize = 4;
pub const NSApplicationActivationPolicyRegular: isize = 0;
pub const NSApplicationActivationPolicyAccessory: isize = 1;
pub const NSApplicationActivationPolicyProhibited: isize = 2;
pub const NSVariableStatusItemLength: CGFloat = -1.0;
pub const NSSquareStatusItemLength: CGFloat = -2.0;
pub const NSEventTypeLeftMouseDown: usize = 1;
pub const NSEventTypeLeftMouseUp: usize = 2;
pub const NSEventTypeRightMouseDown: usize = 3;
pub const NSEventTypeRightMouseUp: usize = 4;
pub const NSEventMaskLeftMouseDown: u64 = 1 << 1;
pub const NSEventMaskLeftMouseUp: u64 = 1 << 2;
pub const NSEventMaskRightMouseDown: u64 = 1 << 3;
pub const NSEventMaskRightMouseUp: u64 = 1 << 4;
pub const NSEventModifierFlagControl: usize = 1 << 18;
pub const NSControlStateValueOff: isize = 0;
pub const NSControlStateValueOn: isize = 1;

// POSIX / Darwin
pub const LOCK_SH: i32 = 1;
pub const LOCK_EX: i32 = 2;
pub const LOCK_NB: i32 = 4;
pub const LOCK_UN: i32 = 8;
pub const SIGINT: i32 = 2;
pub const SIGKILL: i32 = 9;
pub const SIGTERM: i32 = 15;
pub const STDIN_FILENO: i32 = 0;
pub const STDOUT_FILENO: i32 = 1;
pub const STDERR_FILENO: i32 = 2;

// ============================================================================
// Liên kết framework hệ thống
// ============================================================================

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFAllocatorDefault: CFAllocatorRef;
    pub static kCFBooleanTrue: CFBooleanRef;
    pub static kCFBooleanFalse: CFBooleanRef;
    pub static kCFRunLoopCommonModes: CFRunLoopMode;
    pub static kCFRunLoopDefaultMode: CFRunLoopMode;
    // Biến toàn cục là struct (không phải con trỏ) — chỉ lấy địa chỉ bằng `&raw const`.
    pub static kCFTypeDictionaryKeyCallBacks: u8;
    pub static kCFTypeDictionaryValueCallBacks: u8;

    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;

    pub fn CFStringGetTypeID() -> CFTypeID;
    pub fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: CFIndex,
        encoding: CFStringEncoding,
        is_external_representation: Boolean,
    ) -> CFStringRef;
    pub fn CFStringCreateWithCharacters(
        alloc: CFAllocatorRef,
        chars: *const UniChar,
        num_chars: CFIndex,
    ) -> CFStringRef;
    pub fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    pub fn CFStringGetCharacters(the_string: CFStringRef, range: CFRange, buffer: *mut UniChar);

    pub fn CFDictionaryCreate(
        alloc: CFAllocatorRef,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: CFIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFDictionaryRef;

    pub fn CFNumberCreate(
        alloc: CFAllocatorRef,
        the_type: CFNumberType,
        value_ptr: *const c_void,
    ) -> CFNumberRef;
    pub fn CFNumberGetValue(
        number: CFNumberRef,
        the_type: CFNumberType,
        value_ptr: *mut c_void,
    ) -> Boolean;

    pub fn CFMachPortCreateRunLoopSource(
        allocator: CFAllocatorRef,
        port: CFMachPortRef,
        order: CFIndex,
    ) -> CFRunLoopSourceRef;
    pub fn CFMachPortInvalidate(port: CFMachPortRef);

    pub fn CFRunLoopGetMain() -> CFRunLoopRef;
    pub fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    pub fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFRunLoopMode);
    pub fn CFRunLoopRemoveSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFRunLoopMode);
    pub fn CFRunLoopSourceInvalidate(source: CFRunLoopSourceRef);

    pub fn CFRunLoopTimerCreate(
        allocator: CFAllocatorRef,
        fire_date: CFAbsoluteTime,
        interval: CFTimeInterval,
        flags: usize,
        order: CFIndex,
        callout: CFRunLoopTimerCallBack,
        context: *mut CFRunLoopTimerContext,
    ) -> CFRunLoopTimerRef;
    pub fn CFRunLoopAddTimer(rl: CFRunLoopRef, timer: CFRunLoopTimerRef, mode: CFRunLoopMode);
    pub fn CFRunLoopRemoveTimer(rl: CFRunLoopRef, timer: CFRunLoopTimerRef, mode: CFRunLoopMode);
    pub fn CFRunLoopTimerInvalidate(timer: CFRunLoopTimerRef);
    pub fn CFAbsoluteTimeGetCurrent() -> CFAbsoluteTime;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn CGEventTapCreate(
        tap: CGEventTapLocation,
        place: CGEventTapPlacement,
        options: CGEventTapOptions,
        events_of_interest: CGEventMask,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> CFMachPortRef;
    pub fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);

    pub fn CGEventSourceCreate(state_id: CGEventSourceStateID) -> CGEventSourceRef;
    pub fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: CGKeyCode,
        key_down: bool,
    ) -> CGEventRef;
    pub fn CGEventKeyboardSetUnicodeString(
        event: CGEventRef,
        string_length: UniCharCount,
        unicode_string: *const UniChar,
    );
    pub fn CGEventKeyboardGetUnicodeString(
        event: CGEventRef,
        max_string_length: UniCharCount,
        actual_string_length: *mut UniCharCount,
        unicode_string: *mut UniChar,
    );
    pub fn CGEventGetFlags(event: CGEventRef) -> CGEventFlags;
    pub fn CGEventSetFlags(event: CGEventRef, flags: CGEventFlags);
    pub fn CGEventGetIntegerValueField(event: CGEventRef, field: CGEventField) -> i64;
    pub fn CGEventSetIntegerValueField(event: CGEventRef, field: CGEventField, value: i64);
    pub fn CGEventPost(tap: CGEventTapLocation, event: CGEventRef);

    pub fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    pub fn CGColorSpaceRelease(space: CGColorSpaceRef);
    pub fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
    ) -> CGContextRef;
    pub fn CGBitmapContextCreateImage(context: CGContextRef) -> CGImageRef;
    pub fn CGContextRelease(c: CGContextRef);
    pub fn CGImageRelease(image: CGImageRef);
    pub fn CGContextSetRGBFillColor(
        c: CGContextRef,
        red: CGFloat,
        green: CGFloat,
        blue: CGFloat,
        alpha: CGFloat,
    );
    pub fn CGContextSetRGBStrokeColor(
        c: CGContextRef,
        red: CGFloat,
        green: CGFloat,
        blue: CGFloat,
        alpha: CGFloat,
    );
    pub fn CGContextSetLineWidth(c: CGContextRef, width: CGFloat);
    pub fn CGContextSetLineCap(c: CGContextRef, cap: CGLineCap);
    pub fn CGContextSetLineJoin(c: CGContextRef, join: CGLineJoin);
    pub fn CGContextBeginPath(c: CGContextRef);
    pub fn CGContextMoveToPoint(c: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGContextAddLineToPoint(c: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGContextAddArcToPoint(
        c: CGContextRef,
        x1: CGFloat,
        y1: CGFloat,
        x2: CGFloat,
        y2: CGFloat,
        radius: CGFloat,
    );
    pub fn CGContextAddArc(
        c: CGContextRef,
        x: CGFloat,
        y: CGFloat,
        radius: CGFloat,
        start_angle: CGFloat,
        end_angle: CGFloat,
        clockwise: i32,
    );
    pub fn CGContextClosePath(c: CGContextRef);
    pub fn CGContextFillPath(c: CGContextRef);
    pub fn CGContextStrokePath(c: CGContextRef);
    pub fn CGContextFillRect(c: CGContextRef, rect: CGRect);
    pub fn CGContextFillEllipseInRect(c: CGContextRef, rect: CGRect);
    pub fn CGContextClearRect(c: CGContextRef, rect: CGRect);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub static kAXTrustedCheckOptionPrompt: CFStringRef;

    pub fn AXIsProcessTrusted() -> Boolean;
    pub fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> Boolean;
    pub fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    pub fn AXUIElementSetMessagingTimeout(
        element: AXUIElementRef,
        timeout_in_seconds: f32,
    ) -> AXError;
    pub fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    pub fn AXUIElementCopyParameterizedAttributeValue(
        element: AXUIElementRef,
        parameterized_attribute: CFStringRef,
        parameter: CFTypeRef,
        result: *mut CFTypeRef,
    ) -> AXError;
    pub fn AXUIElementIsAttributeSettable(
        element: AXUIElementRef,
        attribute: CFStringRef,
        settable: *mut Boolean,
    ) -> AXError;
    pub fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> AXError;
    pub fn AXValueCreate(the_type: AXValueType, value_ptr: *const c_void) -> AXValueRef;
    pub fn AXValueGetValue(
        value: AXValueRef,
        the_type: AXValueType,
        value_ptr: *mut c_void,
    ) -> Boolean;
    pub fn AXValueGetTypeID() -> CFTypeID;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    pub fn IsSecureEventInputEnabled() -> Boolean;
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    pub static NSWorkspaceDidActivateApplicationNotification: Id;
    pub static NSApplicationWillTerminateNotification: Id;
}

#[link(name = "objc")]
unsafe extern "C" {
    pub fn objc_getClass(name: *const c_char) -> Class;
    pub fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_allocateClassPair(
        superclass: Class,
        name: *const c_char,
        extra_bytes: usize,
    ) -> Class;
    pub fn objc_registerClassPair(cls: Class);
    pub fn class_addMethod(cls: Class, name: Sel, imp: Imp, types: *const c_char) -> u8;
    pub fn objc_autoreleasePoolPush() -> *mut c_void;
    pub fn objc_autoreleasePoolPop(pool: *mut c_void);
    pub fn objc_msgSend();
}

// libSystem (GCD + POSIX) — tự động liên kết trên macOS.
unsafe extern "C" {
    // `_dispatch_main_q` là struct `dispatch_queue_s` (không phải con trỏ); luôn lấy địa chỉ bằng
    // `&raw mut _dispatch_main_q`. Lưu ý `dispatch_get_main_queue` là macro C, không phải symbol.
    pub static mut _dispatch_main_q: u8;
    pub fn dispatch_async_f(
        queue: *mut c_void,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );

    pub fn flock(fd: i32, operation: i32) -> i32;
    pub fn getuid() -> u32;
    pub fn kill(pid: i32, sig: i32) -> i32;
    pub fn signal(sig: i32, handler: unsafe extern "C" fn(i32)) -> usize;
    pub fn isatty(fd: i32) -> i32;
}

// ============================================================================
// RAII & tiện ích CoreFoundation / GCD
// ============================================================================

/// Bọc đối tượng CoreFoundation/CoreGraphics/AX có sở hữu (+1 retain count) và gọi `CFRelease`
/// tự động khi ra khỏi phạm vi.
pub struct CFGuard<T = c_void>(*const T);

impl<T> CFGuard<T> {
    /// Nhận quyền sở hữu một con trỏ CF hợp lệ (+1 retain). Trả `None` nếu null.
    ///
    /// # Safety
    /// `ptr` phải là null hoặc là tham chiếu CF/CG/AX hợp lệ mà caller sở hữu theo Create/Copy rule.
    pub unsafe fn new(ptr: *const T) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    pub fn as_ptr(&self) -> *const T {
        self.0
    }

    pub fn as_mut_ptr(&self) -> *mut T {
        self.0.cast_mut()
    }

    pub fn as_cf(&self) -> CFTypeRef {
        self.0.cast()
    }

    /// Chuyển quyền sở hữu ra ngoài mà không gọi `CFRelease`.
    pub fn into_raw(self) -> *const T {
        let this = ManuallyDrop::new(self);
        this.0
    }
}

impl CFGuard<c_void> {
    /// Tạo guard từ con trỏ bất biến (`CFStringRef`, `CFDictionaryRef`, `AXUIElementRef`, ...).
    ///
    /// # Safety
    /// `ptr` phải là null hoặc đối tượng CF sở hữu (+1).
    pub unsafe fn from_const(ptr: *const c_void) -> Option<Self> {
        // SAFETY: ủy quyền đúng tiền điều kiện từ caller.
        unsafe { Self::new(ptr) }
    }

    /// Tạo guard từ con trỏ khả biến (`CGEventRef`, `CFMachPortRef`, `CGContextRef`, ...).
    ///
    /// # Safety
    /// `ptr` phải là null hoặc đối tượng CF/CG sở hữu (+1).
    pub unsafe fn from_mut(ptr: *mut c_void) -> Option<Self> {
        // SAFETY: ủy quyền đúng tiền điều kiện từ caller.
        unsafe { Self::new(ptr.cast_const()) }
    }
}

impl<T> Drop for CFGuard<T> {
    fn drop(&mut self) {
        // SAFETY: `self.0` khác null và thuộc quyền sở hữu của `CFGuard`, giải phóng đúng 1 lần.
        unsafe { CFRelease(self.0.cast()) };
    }
}

/// Tạo `CFString` sở hữu (+1) từ `&str` UTF-8.
pub fn cfstring_from_str(s: &str) -> Option<CFGuard> {
    let len = CFIndex::try_from(s.len()).ok()?;
    // SAFETY: `s.as_ptr()` hợp lệ trong `len` byte UTF-8; kết quả theo Create rule thuộc về `CFGuard`.
    unsafe {
        let raw = CFStringCreateWithBytes(null(), s.as_ptr(), len, kCFStringEncodingUTF8, 0);
        CFGuard::from_const(raw)
    }
}

/// Đọc nội dung `CFStringRef` thành chuỗi đơn vị UTF-16 (`Vec<u16>`). Trả `None` nếu null hoặc
/// không đúng kiểu `CFString`.
///
/// # Safety
/// `cf` phải là null hoặc một tham chiếu CoreFoundation (`CFTypeRef`) còn sống hợp lệ.
pub unsafe fn cfstring_to_utf16(cf: CFStringRef) -> Option<Vec<u16>> {
    if cf.is_null() {
        return None;
    }
    // SAFETY: `cf` khác null và là đối tượng CF hợp lệ do caller bảo đảm; kiểm tra kiểu bằng
    // `CFGetTypeID` trước khi gọi các hàm `CFString*`.
    unsafe {
        if CFGetTypeID(cf) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(cf);
        let Ok(n) = usize::try_from(len) else {
            return None;
        };
        let mut buf = vec![0u16; n];
        if n > 0 {
            CFStringGetCharacters(
                cf,
                CFRange {
                    location: 0,
                    length: len,
                },
                buf.as_mut_ptr(),
            );
        }
        Some(buf)
    }
}

/// Đọc `CFStringRef` thành `String` Rust.
///
/// # Safety
/// `cf` phải là null hoặc một tham chiếu CoreFoundation (`CFTypeRef`) còn sống hợp lệ.
pub unsafe fn cfstring_to_string(cf: CFStringRef) -> Option<String> {
    // SAFETY: ủy quyền đúng tiền điều kiện từ caller.
    unsafe { cfstring_to_utf16(cf) }.map(|units| String::from_utf16_lossy(&units))
}

/// Đẩy một closure bất kỳ lên hàng đợi chính AppKit (`_dispatch_main_q`) qua `dispatch_async_f`.
pub fn dispatch_main(f: Box<dyn FnOnce() + Send>) {
    unsafe extern "C" fn trampoline(ctx: *mut c_void) {
        // SAFETY: `ctx` được tạo từ `Box::into_raw(Box::new(f))` ngay bên dưới và được GCD gọi
        // đúng một lần trên luồng chính.
        let task: Box<Box<dyn FnOnce() + Send>> = unsafe { Box::from_raw(ctx.cast()) };
        task();
    }
    let ctx = Box::into_raw(Box::new(f)).cast::<c_void>();
    // SAFETY: `&raw mut _dispatch_main_q` là hàng đợi chính toàn tiến trình của libSystem;
    // quyền sở hữu `ctx` chuyển giao cho `trampoline`.
    unsafe {
        dispatch_async_f((&raw mut _dispatch_main_q).cast(), ctx, trampoline);
    }
}

// ============================================================================
// Tiện ích Objective-C & các wrapper `msg_send_*` an toàn ABI
// ============================================================================

/// Vòng đời autorelease pool Objective-C (push khi tạo, pop khi drop theo thứ tự LIFO).
pub struct AutoreleasePool(*mut c_void);

impl AutoreleasePool {
    pub fn new() -> Self {
        // SAFETY: `objc_autoreleasePoolPush` luôn trả token hợp lệ để pop khi drop.
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Default for AutoreleasePool {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        // SAFETY: `self.0` do `objc_autoreleasePoolPush` tạo ra trên cùng luồng.
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

#[inline]
pub fn class(name: &CStr) -> Class {
    // SAFETY: `name` là chuỗi C kết thúc bằng NUL hợp lệ.
    unsafe { objc_getClass(name.as_ptr()) }
}

#[inline]
pub fn sel(name: &CStr) -> Sel {
    // SAFETY: `name` là chuỗi C kết thúc bằng NUL hợp lệ.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id0(obj: Id, s: Sel) -> Id {
    // SAFETY: `objc_msgSend` được ép đúng chữ ký non-variadic `(Id, Sel) -> Id`; caller bảo đảm
    // `obj` là đối tượng/class Objective-C hợp lệ (hoặc nil) và selector khớp chữ ký.
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> Id>(objc_msgSend as *const ());
        f(obj, s)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id1(obj: Id, s: Sel, a1: Id) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Id) -> Id`; caller bảo đảm receiver/selector.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id, Id) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id2(obj: Id, s: Sel, a1: Id, a2: Id) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Id, Id) -> Id`; caller bảo đảm receiver/selector.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id, Id) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1, a2)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id, Id, Id) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id3(obj: Id, s: Sel, a1: Id, a2: Id, a3: Id) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Id, Id, Id) -> Id`; caller bảo đảm receiver/selector.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id, Id, Id) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1, a2, a3)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id, Sel, Id) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id_sel_id(obj: Id, s: Sel, a1: Id, a2: Sel, a3: Id) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Id, Sel, Id) -> Id` (vd. `initWithTitle:action:keyEquivalent:`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id, Sel, Id) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1, a2, a3)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, f64) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id_f64(obj: Id, s: Sel, a1: f64) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, f64) -> Id` (vd. `statusItemWithLength:`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, f64) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, NSSize) -> Id`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_id_size(obj: Id, s: Sel, size: NSSize) -> Id {
    // SAFETY: `NSSize` = `{ f64, f64 }` truyền qua thanh ghi FP trên cả arm64 & x86_64.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, NSSize) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, size)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, CGImageRef, NSSize) -> Id`.
///
/// # Safety
/// `obj` và `img` phải hợp lệ, và `s` phải khớp chữ ký `initWithCGImage:size:`.
#[inline]
pub unsafe fn msg_send_id_cgimage_size(obj: Id, s: Sel, img: CGImageRef, size: NSSize) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, CGImageRef, NSSize) -> Id` (`initWithCGImage:size:`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, CGImageRef, NSSize) -> Id>(
            objc_msgSend as *const (),
        );
        f(obj, s, img, size)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, *const c_void, usize, usize) -> Id`.
///
/// # Safety
/// `obj` phải hợp lệ, `bytes` phải đọc được `len` byte, và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_id_bytes_len_enc(
    obj: Id,
    s: Sel,
    bytes: *const c_void,
    len: usize,
    enc: usize,
) -> Id {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, *const c_void, usize, usize) -> Id`.
    unsafe {
        let f = transmute::<
            *const (),
            unsafe extern "C" fn(Id, Sel, *const c_void, usize, usize) -> Id,
        >(objc_msgSend as *const ());
        f(obj, s, bytes, len, enc)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> *const c_char`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký (vd. `UTF8String`).
#[inline]
pub unsafe fn msg_send_cstr0(obj: Id, s: Sel) -> *const c_char {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel) -> *const c_char` (`UTF8String`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> *const c_char>(
            objc_msgSend as *const (),
        );
        f(obj, s)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_void0(obj: Id, s: Sel) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel) -> ()`; caller bảo đảm receiver/selector.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel)>(objc_msgSend as *const ());
        f(obj, s);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_void1(obj: Id, s: Sel, a1: Id) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Id) -> ()`; caller bảo đảm receiver/selector.
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id)>(objc_msgSend as *const ());
        f(obj, s, a1);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id, Id) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải có chữ ký khớp.
#[inline]
pub unsafe fn msg_send_void2(obj: Id, s: Sel, a1: Id, a2: Id) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Id, Id) -> ()`; caller bảo đảm receiver/selector.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id, Id)>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1, a2);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Sel) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký (`setAction:`).
#[inline]
pub unsafe fn msg_send_void_sel(obj: Id, s: Sel, a1: Sel) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, Sel) -> ()` (`setAction:`).
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel, Sel)>(objc_msgSend as *const ());
        f(obj, s, a1);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, BOOL) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_void_bool(obj: Id, s: Sel, a1: bool) {
    // SAFETY: Objective-C `BOOL` là 1 byte 0/1 trên cả arm64 (`_Bool`) và x86_64 (`signed char`).
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel, u8)>(objc_msgSend as *const ());
        f(obj, s, u8::from(a1));
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, NSInteger) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_void_isize(obj: Id, s: Sel, a1: isize) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, isize) -> ()` (`setState:`, `setTag:`).
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel, isize)>(objc_msgSend as *const ());
        f(obj, s, a1);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, u64) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_void_u64(obj: Id, s: Sel, a1: u64) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, u64) -> ()`.
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel, u64)>(objc_msgSend as *const ());
        f(obj, s, a1);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, NSSize) -> ()`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký (`setSize:`).
#[inline]
pub unsafe fn msg_send_void_size(obj: Id, s: Sel, size: NSSize) {
    // SAFETY: `NSSize` truyền qua thanh ghi FP trên cả arm64 & x86_64 (`setSize:`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, NSSize)>(
            objc_msgSend as *const (),
        );
        f(obj, s, size);
    }
}

/// Gửi thông điệp Objective-C `addObserver:selector:name:object:`.
///
/// # Safety
/// `obj`, `observer`, `name` phải là đối tượng Objective-C hợp lệ (`object` có thể null) và `s`
/// phải khớp chữ ký `addObserver:selector:name:object:`.
#[inline]
pub unsafe fn msg_send_void_observer(
    obj: Id,
    s: Sel,
    observer: Id,
    selector: Sel,
    name: Id,
    object: Id,
) {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `addObserver:selector:name:object:`.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id, Sel, Id, Id)>(
            objc_msgSend as *const (),
        );
        f(obj, s, observer, selector, name, object);
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> BOOL`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_bool0(obj: Id, s: Sel) -> bool {
    // SAFETY: đọc `BOOL` dạng `u8` (tránh UB trên x86_64 nếu byte trả về khác 0/1).
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> u8>(objc_msgSend as *const ());
        f(obj, s) != 0
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, Id) -> BOOL`.
///
/// # Safety
/// `obj` phải là đối tượng/class Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_bool1(obj: Id, s: Sel, a1: Id) -> bool {
    // SAFETY: đọc `BOOL` dạng `u8` để an toàn trên cả arm64 & x86_64.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, Id) -> u8>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1) != 0
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, NSInteger) -> BOOL`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp `setActivationPolicy:`.
#[inline]
pub unsafe fn msg_send_bool_isize(obj: Id, s: Sel, a1: isize) -> bool {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `setActivationPolicy:` -> `BOOL`.
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, isize) -> u8>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1) != 0
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> i32`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký (`processIdentifier`).
#[inline]
pub unsafe fn msg_send_i32_0(obj: Id, s: Sel) -> i32 {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel) -> i32` (`processIdentifier`).
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> i32>(objc_msgSend as *const ());
        f(obj, s)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> NSInteger`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_isize0(obj: Id, s: Sel) -> isize {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel) -> isize` (`tag`, `state`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> isize>(
            objc_msgSend as *const (),
        );
        f(obj, s)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel, u64) -> NSInteger`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký (`sendActionOn:`).
#[inline]
pub unsafe fn msg_send_isize_u64(obj: Id, s: Sel, a1: u64) -> isize {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel, u64) -> isize` (`sendActionOn:` trả `NSInteger`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel, u64) -> isize>(
            objc_msgSend as *const (),
        );
        f(obj, s, a1)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> NSUInteger`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_usize0(obj: Id, s: Sel) -> usize {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel) -> usize` (`type`, `modifierFlags`).
    unsafe {
        let f = transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> usize>(
            objc_msgSend as *const (),
        );
        f(obj, s)
    }
}

/// Gửi thông điệp Objective-C `(Id, Sel) -> u64`.
///
/// # Safety
/// `obj` phải là đối tượng Objective-C hợp lệ (hoặc nil) và `s` phải khớp chữ ký.
#[inline]
pub unsafe fn msg_send_u64_0(obj: Id, s: Sel) -> u64 {
    // SAFETY: ép `objc_msgSend` sang đúng chữ ký `(Id, Sel) -> u64`.
    unsafe {
        let f =
            transmute::<*const (), unsafe extern "C" fn(Id, Sel) -> u64>(objc_msgSend as *const ());
        f(obj, s)
    }
}

/// Tăng retain count cho đối tượng Objective-C (`[obj retain]`).
///
/// # Safety
/// `obj` phải là null hoặc đối tượng Objective-C hợp lệ.
#[inline]
pub unsafe fn objc_retain(obj: Id) -> Id {
    if obj.is_null() {
        return null_mut();
    }
    // SAFETY: `obj` là đối tượng Objective-C hợp lệ do caller bảo đảm.
    unsafe { msg_send_id0(obj, sel(c"retain")) }
}

/// Giảm retain count cho đối tượng Objective-C (`[obj release]`).
///
/// # Safety
/// `obj` phải là null hoặc đối tượng Objective-C thuộc quyền sở hữu của caller.
#[inline]
pub unsafe fn objc_release(obj: Id) {
    if !obj.is_null() {
        // SAFETY: `obj` là đối tượng Objective-C thuộc quyền sở hữu của caller.
        unsafe { msg_send_void0(obj, sel(c"release")) };
    }
}

/// Đưa đối tượng Objective-C vào autorelease pool hiện tại (`[obj autorelease]`).
///
/// # Safety
/// `obj` phải là null hoặc đối tượng Objective-C hợp lệ trong một [`AutoreleasePool`].
#[inline]
pub unsafe fn objc_autorelease(obj: Id) -> Id {
    if obj.is_null() {
        return null_mut();
    }
    // SAFETY: `obj` là đối tượng Objective-C hợp lệ và caller có autorelease pool đang hoạt động.
    unsafe { msg_send_id0(obj, sel(c"autorelease")) }
}

/// Tạo `NSString` autoreleased từ `&str` UTF-8.
///
/// # Safety
/// Phải gọi bên trong một [`AutoreleasePool`] đang hoạt động.
pub unsafe fn nsstring(s: &str) -> Id {
    let cls = class(c"NSString");
    if cls.is_null() {
        return null_mut();
    }
    // SAFETY: `alloc` + `initWithBytes:length:encoding:` nhận con trỏ UTF-8 sống suốt lời gọi
    // và trả đối tượng +1, sau đó `autorelease` gắn vào pool hiện tại của caller.
    unsafe {
        let alloc = msg_send_id0(cls, sel(c"alloc"));
        if alloc.is_null() {
            return null_mut();
        }
        let init = msg_send_id_bytes_len_enc(
            alloc,
            sel(c"initWithBytes:length:encoding:"),
            s.as_ptr().cast(),
            s.len(),
            NSUTF8StringEncoding,
        );
        objc_autorelease(init)
    }
}

/// Sao chép nội dung `NSString` sang `String` Rust. Trả `None` nếu `ns` là null hoặc không lấy
/// được `UTF8String`.
///
/// # Safety
/// `ns` phải là null hoặc một đối tượng `NSString` hợp lệ; nên gọi trong [`AutoreleasePool`].
pub unsafe fn nsstring_to_rust(ns: Id) -> Option<String> {
    if ns.is_null() {
        return None;
    }
    // SAFETY: `ns` là `NSString` hợp lệ; con trỏ trả về từ `UTF8String` là chuỗi C kết thúc bằng
    // NUL, được sao chép ngay thành `String` sở hữu trước khi hàm trả về.
    unsafe {
        let ptr = msg_send_cstr0(ns, sel(c"UTF8String"));
        if ptr.is_null() {
            return None;
        }
        Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
    }
}
