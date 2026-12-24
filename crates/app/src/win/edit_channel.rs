//! Kênh sửa chữ bằng message trực tiếp vào ô soạn thảo (EM_SETSEL + EM_REPLACESEL).
//!
//! Notepad Windows 11 (lớp `RichEditD2DPT`) xử lý phím giả lập bất đồng bộ: nhiều ký tự
//! Unicode gửi qua SendInput sau Backspace bị thay hết bằng ký tự cuối ("is" → "ss",
//! "ươ" → "ơơ"). Gửi message đồng bộ thì Notepad sửa chữ một lần, không có hàng đợi.
//! Ý tưởng tham khảo VKey (RichEditEmReplaceSelInjector); code viết riêng cho cua.
//!
//! An toàn khi gõ nhanh: message gửi thẳng được xử lý trước các phím thật còn trong hàng
//! đợi của Notepad, nên trước khi thay phải đọc lại đúng các ký tự sắp xóa. Chưa khớp thì
//! chờ Notepad xử lý kịp (cả lượt tối đa ~80ms, dưới giới hạn 300ms của LL hook), quá hạn thì trả về false để dùng SendInput.

use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetClassNameW, GetForegroundWindow, GetQueueStatus, GetWindowLongW,
    GetWindowThreadProcessId, QS_KEY, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
};

const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_GETPASSWORDCHAR: u32 = 0x00D2;
const ES_PASSWORD: i32 = 0x0020;

/// Kết quả thao tác sửa chữ trên `VerifiedRange` (Spec 2.2):
/// - `Applied`: đã xác minh và thay thế thành công.
/// - `Rejected`: bị từ chối trước khi đụng vào nội dung màn hình (giữ nguyên, không sửa gì).
/// - `Unknown`: đã gọi `EM_SETSEL` nhưng `EM_REPLACESEL` thất bại/không rõ (phải reset, không retry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteResult {
    Applied,
    Rejected,
    Unknown,
}

/// Notepad treo thì bỏ cuộc nhanh, không giữ hook quá lâu.
const TIMEOUT_MS: u32 = 50;
/// Tổng thời gian tối đa cho cả lượt sửa chữ (chờ hàng đợi + kiểm tra + thay), dùng chung một
/// mốc cho mọi bước để hook luôn trả về kịp trước giới hạn 300ms của Windows.
pub const BUDGET: Duration = Duration::from_millis(80);
/// EM_GETSEL chỉ trả vị trí 16 bit qua giá trị trả về.
const MAX_LEN: usize = 0xFFFF;

pub struct Target {
    hwnd: HWND,
    /// RichEdit đếm xuống dòng là 1 ký tự ('\r'), còn WM_GETTEXT trả "\r\n".
    rich: bool,
}

fn send(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<usize> {
    let mut result = 0usize;
    // SAFETY: hwnd là cửa sổ của tiến trình khác; SendMessageTimeoutW an toàn với hwnd
    // không hợp lệ (trả 0). Con trỏ trong l (nếu có) sống suốt lời gọi đồng bộ này.
    let ok =
        unsafe { SendMessageTimeoutW(hwnd, msg, w, l, SMTO_ABORTIFHUNG, TIMEOUT_MS, &mut result) };
    (ok != 0).then_some(result)
}

/// Ô soạn thảo đang focus trong cửa sổ foreground, nếu là Edit/RichEdit.
///
/// Trong lúc gắn vào luồng nhập của app (AttachThreadInput), hai luồng dùng chung hàng đợi
/// phím, nên chờ tới khi hàng đợi hết phím: mọi phím thật gõ trước phím hiện tại đã được
/// app xử lý, message sửa chữ gửi sau đó không bị chen trước chúng.
pub fn focused_edit(deadline: Instant) -> Option<Target> {
    // SAFETY: các hàm chỉ đọc trạng thái; AttachThreadInput luôn được gỡ trước khi ra khỏi khối.
    let hwnd = unsafe {
        let fg = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(fg, null_mut());
        let me = GetCurrentThreadId();
        if thread == 0 || AttachThreadInput(me, thread, 1) == 0 {
            return None;
        }
        let mut drained = false;
        loop {
            if (GetQueueStatus(QS_KEY) >> 16) & QS_KEY == 0 {
                drained = true;
                break;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let focus = GetFocus();
        AttachThreadInput(me, thread, 0);
        if !drained {
            return None;
        }
        focus
    };
    if hwnd.is_null() {
        return None;
    }
    let mut buf = [0u16; 64];
    // SAFETY: buf đủ chỗ, độ dài truyền đúng.
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    let rich = class.starts_with("RichEdit");
    if !(rich || class.eq_ignore_ascii_case("Edit")) {
        return None;
    }
    // Loại ô mật khẩu trước khi đọc nội dung (Spec 2.2).
    // SAFETY: GetWindowLongW chỉ đọc style của hwnd, an toàn với mọi hwnd hợp lệ.
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
    if style & ES_PASSWORD != 0 {
        return None;
    }
    if send(hwnd, EM_GETPASSWORDCHAR, 0, 0).is_some_and(|ch| ch != 0) {
        return None;
    }
    Some(Target { hwnd, rich })
}

impl Target {
    /// Vị trí con trỏ (không có vùng chọn) và nội dung trước con trỏ.
    /// Vị trí con trỏ (không có vùng chọn) và nội dung, tính theo **đơn vị UTF-16** như chính
    /// ô soạn thảo (emoji chiếm 2 đơn vị) — so bằng `char` sẽ lệch khi có emoji phía trước.
    fn caret_and_text(&self) -> Option<(usize, Vec<u16>)> {
        let len = send(self.hwnd, WM_GETTEXTLENGTH, 0, 0)?;
        if len > MAX_LEN {
            return None;
        }
        let sel = send(self.hwnd, EM_GETSEL, 0, 0)?;
        let (start, end) = (sel & 0xFFFF, (sel >> 16) & 0xFFFF);
        if start != end {
            return None;
        }
        let mut buf = vec![0u16; len + 1];
        let n = send(self.hwnd, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as LPARAM)?;
        buf.truncate(n.min(len));
        Some((end, if self.rich { collapse_crlf(&buf) } else { buf }))
    }

    /// Thay `deleted` (các ký tự ngay trước con trỏ) bằng `insert` kèm trạng thái rõ ràng
    /// (`Applied | Rejected | Unknown`) cho đường `VerifiedRange` (không fallback SendInput).
    pub fn replace_verified(&self, deleted: &str, insert: &str, deadline: Instant) -> RewriteResult {
        let deleted: Vec<u16> = deleted.encode_utf16().collect();
        let caret = loop {
            let Some((caret, text)) = self.caret_and_text() else {
                return RewriteResult::Rejected;
            };
            if ends_at(&text, caret, &deleted) {
                break caret;
            }
            if Instant::now() >= deadline {
                return RewriteResult::Rejected;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        let from = caret - deleted.len();
        if send(self.hwnd, EM_SETSEL, from, caret as LPARAM).is_none() {
            return RewriteResult::Rejected;
        }
        let wide: Vec<u16> = insert.encode_utf16().chain(Some(0)).collect();
        if send(self.hwnd, EM_REPLACESEL, 1, wide.as_ptr() as LPARAM).is_some() {
            return RewriteResult::Applied;
        }
        let _ = send(self.hwnd, EM_SETSEL, caret, caret as LPARAM);
        RewriteResult::Unknown
    }

    /// Thay `deleted` (các ký tự ngay trước con trỏ) bằng `insert`.
    /// Trả về false nếu không làm được — khi đó chưa có gì thay đổi trên màn hình.
    pub fn replace(&self, deleted: &str, insert: &str, deadline: Instant) -> bool {
        self.replace_verified(deleted, insert, deadline) == RewriteResult::Applied
    }
}

/// RichEdit đếm xuống dòng là 1 đơn vị ('\r') nhưng WM_GETTEXT trả "\r\n": bỏ '\n' sau '\r'.
fn collapse_crlf(text: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len());
    for (i, &u) in text.iter().enumerate() {
        if u == 0x0A && i > 0 && text[i - 1] == 0x0D {
            continue;
        }
        out.push(u);
    }
    out
}

/// `text[..caret]` kết thúc bằng `deleted` (mọi thứ tính theo đơn vị UTF-16).
fn ends_at(text: &[u16], caret: usize, deleted: &[u16]) -> bool {
    caret <= text.len() && caret >= deleted.len() && text[caret - deleted.len()..caret] == *deleted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn khop_dung_khi_co_emoji_phia_truoc() {
        // "😀 viê" — emoji chiếm 2 đơn vị UTF-16, con trỏ ở cuối (vị trí 6, không phải 5).
        let text = u("😀 viê");
        assert_eq!(text.len(), 6);
        assert!(ends_at(&text, 6, &u("ê")));
        assert!(ends_at(&text, 6, &u("viê")));
        assert!(!ends_at(&text, 5, &u("ê")));
    }

    #[test]
    fn bo_lf_sau_cr_cho_richedit() {
        assert_eq!(collapse_crlf(&u("a\r\nb\r\n😀c")), u("a\rb\r😀c"));
        assert_eq!(collapse_crlf(&u("\nx")), u("\nx"));
    }
}
