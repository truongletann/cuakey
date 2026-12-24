//! Gửi phím giả lập bằng SendInput.

use cua_core::Action;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, SendInput, VK_BACK,
};

/// Đánh dấu phím do chính `cua` gửi, để hook bỏ qua (không xử lý lại).
pub const MAGIC: usize = 0x6375_6100; // "cua\0"

/// Ký tự giả gõ trước khi xóa (chỉ cho trình duyệt/Excel, xem `apps::needs_autocomplete_breaker`):
/// thay thế đoạn gợi ý autocomplete đang bôi đen để Backspace sau đó xóa đúng ký tự.
/// Ký tự này bị xóa ngay trong cùng lô SendInput nên không hiện lên màn hình.
const AUTOCOMPLETE_BREAKER: u16 = b'~' as u16;

fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

fn unicode(buf: &mut Vec<INPUT>, unit: u16) {
    buf.push(key(0, unit, KEYEVENTF_UNICODE));
    buf.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
}

fn backspace(buf: &mut Vec<INPUT>) {
    buf.push(key(VK_BACK, 0x0E, 0));
    buf.push(key(VK_BACK, 0x0E, KEYEVENTF_KEYUP));
}

/// Phím gốc cần gửi lại sau khi sửa chữ (vd. Space sau khi khôi phục từ tiếng Anh).
pub struct Original {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
}

/// Thực hiện Action trong một lần SendInput duy nhất (không để phím thật chen giữa).
/// Chờ giữa lô xóa và lô gõ. Notepad Windows 11 (RichEdit qua TSF) xử lý phím bất đồng bộ:
/// nếu Backspace và nhiều ký tự Unicode nằm chung một lô, mọi ký tự bị thay bằng ký tự cuối
/// ("is" → "ss", "ắng" → "ggg"). Đo trên Notepad: chung lô đúng 1/5 lần, tách lô + chờ 2ms
/// đúng 5/5. Chỉ áp dụng khi vừa xóa vừa gõ, phím thường không bị chậm.
const DELETE_SETTLE: std::time::Duration = std::time::Duration::from_millis(2);

fn submit(buf: &[INPUT]) -> bool {
    if buf.is_empty() {
        return true;
    }
    // SAFETY: `buf` là mảng INPUT hợp lệ, độ dài và kích thước phần tử truyền đúng;
    // SendInput chỉ đọc mảng trong thời gian gọi.
    let sent = unsafe { SendInput(buf.len() as u32, buf.as_ptr(), size_of::<INPUT>() as i32) };
    sent as usize == buf.len()
}

/// Phím gốc: nhấn rồi nhả. Gửi cả lệnh nhả để phím không bị coi là còn giữ khi lệnh nhả
/// thật đã đi qua trước (gõ nhanh).
fn original_keys(buf: &mut Vec<INPUT>, o: &Original) {
    let flags = if o.extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
    buf.push(key(o.vk, o.scan, flags));
    buf.push(key(o.vk, o.scan, flags | KEYEVENTF_KEYUP));
}

/// Chỉ gửi lại phím gốc (sau khi chữ đã được sửa bằng kênh khác).
/// Trả về `false` nếu SendInput gửi thiếu sự kiện.
pub fn send_original(o: &Original) -> bool {
    let mut buf = Vec::with_capacity(2);
    original_keys(&mut buf, o);
    submit(&buf)
}

/// Thực hiện Action: lô 1 xóa (ký tự giả nếu `breaker` + Backspace), lô 2 gõ chữ mới + phím gốc.
/// Trả về `false` nếu có lô gửi thiếu sự kiện (tầng gọi phải hủy state, không retry mù).
pub fn send(action: &Action, original: Option<&Original>, breaker: bool) -> bool {
    let mut erase = Vec::with_capacity(4 + 2 * action.delete);
    if action.delete > 0 {
        let extra = if breaker {
            unicode(&mut erase, AUTOCOMPLETE_BREAKER);
            1
        } else {
            0
        };
        for _ in 0..action.delete + extra {
            backspace(&mut erase);
        }
    }
    let mut write = Vec::with_capacity(4 + 2 * action.insert.len());
    for unit in action.insert.encode_utf16() {
        unicode(&mut write, unit);
    }
    if let Some(o) = original {
        original_keys(&mut write, o);
    }

    if !submit(&erase) {
        return false;
    }
    if !erase.is_empty() && !write.is_empty() {
        std::thread::sleep(DELETE_SETTLE);
    }
    submit(&write)
}
