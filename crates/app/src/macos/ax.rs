//! Tầng Accessibility (TCC, phát hiện ô mật khẩu, và `VerifiedRange` cho `Esc` sau Space).
//!
//! Mọi truy vấn AX đều đặt timeout 50 ms (`AXUIElementSetMessagingTimeout`) để không bao giờ
//! làm treo callback `CGEventTap`, chỉ đọc lát cắt UTF-16 qua `AXStringForRange`, và từ chối
//! tuyệt đối khi gặp ô mật khẩu (`IsSecureEventInputEnabled` hoặc `AXSecureTextField`).

use std::ffi::c_void;
use std::ptr::null;

use super::ffi::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElementCopyAttributeValue,
    AXUIElementCopyParameterizedAttributeValue, AXUIElementCreateSystemWide,
    AXUIElementIsAttributeSettable, AXUIElementRef, AXUIElementSetAttributeValue,
    AXUIElementSetMessagingTimeout, AXValueCreate, AXValueGetTypeID, AXValueGetValue, Boolean,
    CFDictionaryCreate, CFGetTypeID, CFGuard, CFIndex, CFRange, CFStringRef, CFTypeRef,
    IsSecureEventInputEnabled, cfstring_from_str, cfstring_to_string, cfstring_to_utf16,
    kAXErrorSuccess, kAXTrustedCheckOptionPrompt, kAXValueTypeCFRange, kCFBooleanTrue,
    kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks,
};

/// Timeout 50 ms cho mọi lệnh gọi AX IPC để bảo vệ `CGEventTap` khỏi bị macOS vô hiệu hóa.
const AX_TIMEOUT_SECS: f32 = 0.05;

/// Kết quả sửa chữ trên `VerifiedRange` (khớp `cua-level2-spec-v1.md` §2.2):
/// - `Applied`: đã xác minh đúng lát cắt UTF-16 và thay thế thành công.
/// - `Rejected`: bị từ chối trước khi thay đổi vùng chọn hay nội dung màn hình.
/// - `Unknown`: đã đổi vùng chọn nhưng bước ghi `AXSelectedText` thất bại (phải reset, không retry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteResult {
    Applied,
    Rejected,
    Unknown,
}

/// Ứng dụng hiện tại đã được cấp quyền Accessibility chưa.
/// Khi `prompt = true`, macOS sẽ mở hộp thoại nhắc người dùng cấp quyền 1 lần.
pub fn is_trusted(prompt: bool) -> bool {
    if !prompt {
        // SAFETY: `AXIsProcessTrusted` không có tiền điều kiện.
        return unsafe { AXIsProcessTrusted() != 0 };
    }
    // SAFETY: `kAXTrustedCheckOptionPrompt` và `kCFBooleanTrue` là hằng số CF toàn cục sống suốt
    // vòng đời tiến trình; dictionary tạo ra được giải phóng qua `CFGuard`.
    unsafe {
        let key: *const c_void = kAXTrustedCheckOptionPrompt;
        let val: *const c_void = kCFBooleanTrue;
        let dict = CFGuard::from_const(CFDictionaryCreate(
            null(),
            &raw const key,
            &raw const val,
            1,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        ));
        match dict {
            Some(d) => AXIsProcessTrustedWithOptions(d.as_cf()) != 0,
            None => AXIsProcessTrusted() != 0,
        }
    }
}

/// Secure Event Input của hệ điều hành có đang bật không (O(1), không IPC).
pub fn is_secure_input() -> bool {
    // SAFETY: `IsSecureEventInputEnabled` không có tiền điều kiện.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Lấy `AXUIElement` đang nhận focus với timeout 50 ms trên cả đối tượng system-wide lẫn phần tử.
fn focused_element() -> Option<CFGuard> {
    // SAFETY: `AXUIElementCreateSystemWide` trả về đối tượng sở hữu (+1) được quản lý bởi `CFGuard`.
    let sys = unsafe { CFGuard::from_const(AXUIElementCreateSystemWide()) }?;
    // SAFETY: `sys` là `AXUIElementRef` hợp lệ.
    unsafe {
        let _ = AXUIElementSetMessagingTimeout(sys.as_cf(), AX_TIMEOUT_SECS);
    }
    let attr = cfstring_from_str("AXFocusedUIElement")?;
    let mut raw: CFTypeRef = null();
    // SAFETY: `sys` và `attr` là CF hợp lệ; `raw` nhận tham chiếu sở hữu (+1) khi trả `kAXErrorSuccess`.
    let err = unsafe { AXUIElementCopyAttributeValue(sys.as_cf(), attr.as_cf(), &raw mut raw) };
    if err != kAXErrorSuccess || raw.is_null() {
        return None;
    }
    // SAFETY: `AXUIElementCopyAttributeValue` trả đối tượng sở hữu theo Copy rule.
    let elem = unsafe { CFGuard::from_const(raw) }?;
    // SAFETY: đặt timeout 50 ms cho mọi truy vấn tiếp theo trên phần tử focus.
    unsafe {
        let _ = AXUIElementSetMessagingTimeout(elem.as_cf(), AX_TIMEOUT_SECS);
    }
    Some(elem)
}

/// Phần tử AX cho trước có phải ô nhập mật khẩu (`AXSecureTextField`) không.
fn is_element_secure(elem: AXUIElementRef) -> bool {
    let Some(attr) = cfstring_from_str("AXSubrole") else {
        return false;
    };
    let mut raw: CFTypeRef = null();
    // SAFETY: `elem` và `attr` hợp lệ; `raw` được sở hữu nếu `err == kAXErrorSuccess`.
    let err = unsafe { AXUIElementCopyAttributeValue(elem, attr.as_cf(), &raw mut raw) };
    if err != kAXErrorSuccess || raw.is_null() {
        return false;
    }
    // SAFETY: `raw` khác null và thuộc sở hữu của chúng ta theo Copy rule.
    let Some(subrole) = (unsafe { CFGuard::from_const(raw) }) else {
        return false;
    };
    // SAFETY: `subrole.as_cf()` là tham chiếu CF hợp lệ còn sống trong `CFGuard`.
    let text = unsafe { cfstring_to_string(subrole.as_cf()) };
    matches!(text.as_deref(), Some("AXSecureTextField"))
}

/// Ô đang focus có phải `AXSecureTextField` không.
pub fn is_secure_focused() -> bool {
    let Some(elem) = focused_element() else {
        return false;
    };
    is_element_secure(elem.as_cf())
}

fn is_attribute_settable(elem: AXUIElementRef, attr: CFStringRef) -> bool {
    let mut settable: Boolean = 0;
    // SAFETY: `elem` và `attr` hợp lệ; `settable` là biến cục bộ hợp lệ để ghi.
    let err = unsafe { AXUIElementIsAttributeSettable(elem, attr, &raw mut settable) };
    err == kAXErrorSuccess && settable != 0
}

/// Xác minh đoạn văn bản ngay trước con trỏ bằng `AXStringForRange` (theo đơn vị UTF-16) và thay
/// bằng `replacement` qua `AXSelectedTextRange` + `AXSelectedText`.
///
/// Tuyệt đối không fallback sang bơm phím `CGEventPost`.
pub fn replace_verified(expected: &str, replacement: &str) -> RewriteResult {
    if expected.is_empty() || is_secure_input() {
        return RewriteResult::Rejected;
    }
    let expected_utf16: Vec<u16> = expected.encode_utf16().collect();
    let Ok(expected_len) = CFIndex::try_from(expected_utf16.len()) else {
        return RewriteResult::Rejected;
    };

    // 1. Lấy phần tử đang focus (timeout 50 ms) và loại ô mật khẩu.
    let Some(elem) = focused_element() else {
        return RewriteResult::Rejected;
    };
    if is_element_secure(elem.as_cf()) {
        return RewriteResult::Rejected;
    }

    // 2. Xác minh trước cả `AXSelectedTextRange` lẫn `AXSelectedText` đều ghi được.
    let Some(attr_range) = cfstring_from_str("AXSelectedTextRange") else {
        return RewriteResult::Rejected;
    };
    let Some(attr_text) = cfstring_from_str("AXSelectedText") else {
        return RewriteResult::Rejected;
    };
    if !is_attribute_settable(elem.as_cf(), attr_range.as_cf())
        || !is_attribute_settable(elem.as_cf(), attr_text.as_cf())
    {
        return RewriteResult::Rejected;
    }

    // 3. Đọc `AXSelectedTextRange` dạng `CFRange`: yêu cầu không có vùng chọn (`length == 0`)
    //    và `location >= expected_utf16.len()`.
    let mut sel_raw: CFTypeRef = null();
    // SAFETY: `elem` và `attr_range` là đối tượng AX/CF hợp lệ.
    let err = unsafe {
        AXUIElementCopyAttributeValue(elem.as_cf(), attr_range.as_cf(), &raw mut sel_raw)
    };
    if err != kAXErrorSuccess || sel_raw.is_null() {
        return RewriteResult::Rejected;
    }
    // SAFETY: `sel_raw` thuộc sở hữu theo Copy rule.
    let Some(sel_val) = (unsafe { CFGuard::from_const(sel_raw) }) else {
        return RewriteResult::Rejected;
    };
    let mut sel_range = CFRange::default();
    // SAFETY: kiểm tra đúng `AXValueGetTypeID` trước khi giải mã `CFRange` vào biến cục bộ.
    let got_range = unsafe {
        CFGetTypeID(sel_val.as_cf()) == AXValueGetTypeID()
            && AXValueGetValue(
                sel_val.as_cf(),
                kAXValueTypeCFRange,
                (&raw mut sel_range).cast(),
            ) != 0
    };
    if !got_range || sel_range.length != 0 || sel_range.location < expected_len {
        return RewriteResult::Rejected;
    }
    let caret = sel_range.location;

    // 4. Đọc đúng lát cắt `[caret - len, len]` bằng `AXStringForRange` và so khớp từng đơn vị UTF-16.
    let target_range = CFRange {
        location: caret - expected_len,
        length: expected_len,
    };
    // SAFETY: `target_range` là `CFRange` cục bộ sống suốt lời gọi `AXValueCreate`; kết quả thuộc `CFGuard`.
    let Some(target_range_val) = (unsafe {
        CFGuard::from_const(AXValueCreate(
            kAXValueTypeCFRange,
            (&raw const target_range).cast(),
        ))
    }) else {
        return RewriteResult::Rejected;
    };
    let Some(attr_str_for_range) = cfstring_from_str("AXStringForRange") else {
        return RewriteResult::Rejected;
    };
    let mut slice_raw: CFTypeRef = null();
    // SAFETY: mọi tham số đều là đối tượng AX/CF hợp lệ; `slice_raw` thuộc sở hữu khi thành công.
    let err = unsafe {
        AXUIElementCopyParameterizedAttributeValue(
            elem.as_cf(),
            attr_str_for_range.as_cf(),
            target_range_val.as_cf(),
            &raw mut slice_raw,
        )
    };
    if err != kAXErrorSuccess || slice_raw.is_null() {
        return RewriteResult::Rejected;
    }
    // SAFETY: `slice_raw` được sở hữu theo Copy rule.
    let Some(slice_cf) = (unsafe { CFGuard::from_const(slice_raw) }) else {
        return RewriteResult::Rejected;
    };
    // SAFETY: `slice_cf.as_cf()` là tham chiếu CF hợp lệ còn sống trong `CFGuard`.
    let Some(slice_utf16) = (unsafe { cfstring_to_utf16(slice_cf.as_cf()) }) else {
        return RewriteResult::Rejected;
    };
    if slice_utf16 != expected_utf16 {
        return RewriteResult::Rejected;
    }

    // Chuẩn bị sẵn `CFString` thay thế trước khi đụng vào vùng chọn của app.
    let Some(replacement_cf) = cfstring_from_str(replacement) else {
        return RewriteResult::Rejected;
    };

    // 5. Chọn đúng vùng đã xác minh; nếu lỗi thì chưa sửa gì -> `Rejected`.
    // SAFETY: `elem`, `attr_range`, `target_range_val` đều là đối tượng AX/CF hợp lệ.
    let err = unsafe {
        AXUIElementSetAttributeValue(elem.as_cf(), attr_range.as_cf(), target_range_val.as_cf())
    };
    if err != kAXErrorSuccess {
        return RewriteResult::Rejected;
    }

    // 6. Ghi `AXSelectedText`; nếu lỗi, cố khôi phục con trỏ về `{ caret, 0 }` và trả `Unknown`.
    // SAFETY: `elem`, `attr_text`, `replacement_cf` đều là đối tượng AX/CF hợp lệ.
    let err = unsafe {
        AXUIElementSetAttributeValue(elem.as_cf(), attr_text.as_cf(), replacement_cf.as_cf())
    };
    if err == kAXErrorSuccess {
        return RewriteResult::Applied;
    }

    let restore_range = CFRange {
        location: caret,
        length: 0,
    };
    // SAFETY: `restore_range` là biến cục bộ hợp lệ; kết quả `AXValueCreate` được giải phóng qua `CFGuard`.
    if let Some(restore_val) = unsafe {
        CFGuard::from_const(AXValueCreate(
            kAXValueTypeCFRange,
            (&raw const restore_range).cast(),
        ))
    } {
        // SAFETY: `elem`, `attr_range`, `restore_val` là đối tượng AX/CF hợp lệ.
        let _ = unsafe {
            AXUIElementSetAttributeValue(elem.as_cf(), attr_range.as_cf(), restore_val.as_cf())
        };
    }
    RewriteResult::Unknown
}
