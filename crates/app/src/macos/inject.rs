//! Bơm phím giả lập trên macOS bằng `CGEventPost` với nguồn sự kiện riêng tư (`Private`).
//!
//! Mọi sự kiện tổng hợp đều gắn `kCGEventSourceUserData = MAGIC` để `CGEventTap` nhận ra và bỏ qua,
//! đồng thời đặt `CGEventSetFlags(..., 0)` cho Backspace và ký tự Unicode để không bao giờ rò
//! trạng thái `Shift`/`CapsLock` vật lý sang chữ vừa gõ.

use std::time::Duration;

use cua_core::Action;

use super::ffi::{
    CFGuard, CGEventCreateKeyboardEvent, CGEventFlags, CGEventKeyboardSetUnicodeString,
    CGEventPost, CGEventSetFlags, CGEventSetIntegerValueField, CGEventSourceCreate,
    CGEventSourceRef, CGKeyCode, kCGEventSourceStatePrivate, kCGEventSourceUserData,
    kCGHIDEventTap,
};
use crate::keys::mac::kvk;

/// Đánh dấu phím do chính `cua` gửi, để `CGEventTap` bỏ qua (không xử lý lại).
pub const MAGIC: i64 = 0x6375_6100; // "cua\0"

/// Ký tự giả gõ trước khi xóa (trình duyệt / ô có gợi ý autocomplete bôi đen):
/// thay thế đoạn gợi ý đang chọn để các phím Backspace sau đó xóa đúng ký tự người dùng đã gõ.
const AUTOCOMPLETE_BREAKER: char = '~';

/// Khoảng nghỉ ngắn giữa lô Backspace và lô gõ ký tự mới để app bất đồng bộ (Electron, trình duyệt)
/// xử lý xong lệnh xóa trước khi nhận chữ thay thế.
const DELETE_SETTLE: Duration = Duration::from_millis(2);

/// Phím gốc cần gửi lại sau khi sửa chữ (vd. Space / dấu câu sau khi khôi phục từ tiếng Anh).
#[derive(Clone, Copy, Debug)]
pub struct Original {
    pub keycode: u16,
    pub flags: u64,
}

fn post_key(src: CGEventSourceRef, keycode: CGKeyCode, flags: CGEventFlags, down: bool) -> bool {
    // SAFETY: `src` là `CGEventSourceRef` hợp lệ; kết quả theo Create rule được quản lý bởi `CFGuard`.
    let Some(ev) = (unsafe { CFGuard::from_mut(CGEventCreateKeyboardEvent(src, keycode, down)) })
    else {
        return false;
    };
    // SAFETY: `ev` là `CGEventRef` hợp lệ còn sống trong `CFGuard`.
    unsafe {
        CGEventSetIntegerValueField(ev.as_mut_ptr(), kCGEventSourceUserData, MAGIC);
        CGEventSetFlags(ev.as_mut_ptr(), flags);
        CGEventPost(kCGHIDEventTap, ev.as_mut_ptr());
    }
    true
}

fn post_unicode_char(src: CGEventSourceRef, ch: char) -> bool {
    let mut buf = [0u16; 2];
    let units = ch.encode_utf16(&mut buf);
    for down in [true, false] {
        // SAFETY: `src` là `CGEventSourceRef` hợp lệ; kết quả thuộc quyền sở hữu của `CFGuard`.
        let Some(ev) = (unsafe { CFGuard::from_mut(CGEventCreateKeyboardEvent(src, 0, down)) })
        else {
            return false;
        };
        // SAFETY: `ev` là `CGEventRef` hợp lệ và `units` chứa 1 hoặc 2 đơn vị UTF-16 hợp lệ trong
        // suốt lời gọi `CGEventKeyboardSetUnicodeString`.
        unsafe {
            CGEventSetIntegerValueField(ev.as_mut_ptr(), kCGEventSourceUserData, MAGIC);
            CGEventSetFlags(ev.as_mut_ptr(), 0);
            CGEventKeyboardSetUnicodeString(ev.as_mut_ptr(), units.len(), units.as_ptr());
            CGEventPost(kCGHIDEventTap, ev.as_mut_ptr());
        }
    }
    true
}

/// Thực hiện [`Action`]:
/// 1. Nếu `action.delete > 0`: gửi `'~'` rồi `delete + 1` Backspace khi `breaker == true`, ngược
///    lại gửi `delete` Backspace (`flags = 0`).
/// 2. Nếu vừa xóa vừa chèn chữ mới: chờ 2 ms (`DELETE_SETTLE`).
/// 3. Gửi từng Unicode scalar của `action.insert` (1 hoặc 2 đơn vị UTF-16 mỗi cặp keyDown/keyUp,
///    `flags = 0`).
/// 4. Nếu có `original`: gửi lại phím gốc kèm `keycode` và `flags` ban đầu (nhấn rồi nhả).
///
/// Trả về `false` nếu bất kỳ lệnh tạo sự kiện `CGEvent` nào thất bại.
pub fn send(action: &Action, original: Option<&Original>, breaker: bool) -> bool {
    if action.delete == 0 && action.insert.is_empty() && original.is_none() {
        return true;
    }
    // SAFETY: `CGEventSourceCreate` tạo nguồn sự kiện riêng tư (+1 retain), giải phóng qua `CFGuard`.
    let Some(src) = (unsafe { CFGuard::from_mut(CGEventSourceCreate(kCGEventSourceStatePrivate)) })
    else {
        return false;
    };

    if action.delete > 0 {
        let extra = if breaker {
            if !post_unicode_char(src.as_mut_ptr(), AUTOCOMPLETE_BREAKER) {
                return false;
            }
            1
        } else {
            0
        };
        for _ in 0..action.delete + extra {
            if !post_key(src.as_mut_ptr(), kvk::DELETE, 0, true)
                || !post_key(src.as_mut_ptr(), kvk::DELETE, 0, false)
            {
                return false;
            }
        }
    }

    if action.delete > 0 && !action.insert.is_empty() {
        std::thread::sleep(DELETE_SETTLE);
    }

    for ch in action.insert.chars() {
        if !post_unicode_char(src.as_mut_ptr(), ch) {
            return false;
        }
    }

    if let Some(o) = original
        && (!post_key(src.as_mut_ptr(), o.keycode, o.flags, true)
            || !post_key(src.as_mut_ptr(), o.keycode, o.flags, false))
    {
        return false;
    }

    true
}
