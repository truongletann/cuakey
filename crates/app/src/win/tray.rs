//! Icon V/E trên khay hệ thống + menu chuột phải.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, POINT};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, GetCursorPos, GetSystemMetrics,
    HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    RegisterClassW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WNDCLASSW, WNDPROC,
};

use super::wide;

/// Message khay gửi về cửa sổ ẩn khi người dùng click icon.
pub const WM_TRAY: u32 = WM_APP + 1;
/// Yêu cầu ghi bảng chế độ theo app xuống file.
pub const WM_SAVE_APPS: u32 = WM_APP + 2;
/// Yêu cầu ghi hồ sơ học cá nhân (`learn.tsv`) xuống file ngoài hook.
pub const WM_SAVE_LEARN: u32 = WM_APP + 3;
pub const CMD_TOGGLE: i32 = 1;
pub const CMD_QUIT: i32 = 2;
pub const CMD_UNINSTALL: i32 = 3;
pub const CMD_UPDATE: i32 = 4;
pub const CMD_OPEN_CONFIG: i32 = 5;

const ICON_V: u16 = 2;
const ICON_E: u16 = 3;

#[derive(Clone, Copy)]
pub struct Tray {
    pub hwnd: HWND,
    icon_v: HICON,
    icon_e: HICON,
}

fn load_icon(module: HINSTANCE, id: u16) -> HICON {
    // SAFETY: GetSystemMetrics không có tiền điều kiện.
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) };
    // SAFETY: `module` là module hiện tại; id là resource ICON có trong cua.rc
    // (MAKEINTRESOURCE: id nhỏ ép thành con trỏ).
    unsafe {
        LoadImageW(
            module,
            id as usize as *const u16,
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
    }
}

impl Tray {
    pub fn create(module: HINSTANCE, wndproc: WNDPROC) -> Option<Tray> {
        let class = wide("cua-tray");
        let wc = WNDCLASSW {
            lpfnWndProc: wndproc,
            hInstance: module,
            lpszClassName: class.as_ptr(),
            // SAFETY: WNDCLASSW là POD; các trường còn lại để 0 là hợp lệ.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `wc` hợp lệ, `class` sống tới hết hàm (Windows sao chép tên lớp).
        unsafe { RegisterClassW(&wc) };
        // SAFETY: lớp vừa đăng ký; cửa sổ ẩn (không WS_VISIBLE), chỉ để nhận message khay.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null_mut(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        Some(Tray {
            hwnd,
            icon_v: load_icon(module, ICON_V),
            icon_e: load_icon(module, ICON_E),
        })
    }

    fn data(&self, vietnamese: bool) -> NOTIFYICONDATAW {
        // SAFETY: NOTIFYICONDATAW là POD, khởi tạo 0 hợp lệ.
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = self.hwnd;
        d.uID = 1;
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = if vietnamese { self.icon_v } else { self.icon_e };
        let mode = if vietnamese {
            "Tiếng Việt"
        } else {
            "English"
        };
        let tip = format!("cua {} — {mode} (Ctrl+Shift)", env!("CARGO_PKG_VERSION"));
        for (dst, src) in d.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
            *dst = src;
        }
        d
    }

    pub fn add(&self, vietnamese: bool) -> bool {
        // SAFETY: `data` trả về struct hợp lệ, Windows chỉ đọc trong lời gọi.
        unsafe { Shell_NotifyIconW(NIM_ADD, &self.data(vietnamese)) != 0 }
    }

    pub fn set(&self, vietnamese: bool) -> bool {
        let d = self.data(vietnamese);
        // SAFETY: như `add`; nếu icon chưa được gắn hoặc bị Explorer xóa thì thử NIM_ADD lại.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) != 0 || Shell_NotifyIconW(NIM_ADD, &d) != 0 }
    }

    /// Thông báo bong bóng trên icon khay (vd. "Đã cập nhật lên v0.1.6").
    pub fn notify(&self, vietnamese: bool, title: &str, text: &str) {
        let mut d = self.data(vietnamese);
        d.uFlags |= NIF_INFO;
        d.dwInfoFlags = NIIF_INFO;
        for (dst, src) in d.szInfoTitle.iter_mut().zip(title.encode_utf16().take(63)) {
            *dst = src;
        }
        for (dst, src) in d.szInfo.iter_mut().zip(text.encode_utf16().take(255)) {
            *dst = src;
        }
        // SAFETY: như `add`.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }

    pub fn remove(&self) {
        // SAFETY: như `add`.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data(true)) };
    }

    /// Hiện menu chuột phải, trả về lệnh được chọn (0 nếu đóng menu).
    /// Dòng đầu là phiên bản đang chạy (mờ, không bấm được).
    /// `installed`: đang chạy bản đã cài → có mục kiểm tra cập nhật và gỡ cài đặt.
    pub fn menu(&self, vietnamese: bool, installed: bool) -> i32 {
        let toggle = wide("Tiếng Việt\tCtrl+Shift");
        let open_cfg = wide("Mở thư mục cấu hình…");
        let quit = wide("Thoát cua");
        let uninstall = wide("Gỡ cài đặt cua…");
        let update = wide("Kiểm tra cập nhật…");
        let version = wide(concat!("CuaKey v", env!("CARGO_PKG_VERSION")));
        // SAFETY: tạo/hủy menu cục bộ; chuỗi sống tới hết hàm; hwnd là cửa sổ khay của ta.
        unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, version.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            let flags = MF_STRING | if vietnamese { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, CMD_TOGGLE as usize, toggle.as_ptr());
            AppendMenuW(menu, MF_STRING, CMD_OPEN_CONFIG as usize, open_cfg.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
            if installed {
                AppendMenuW(menu, MF_STRING, CMD_UPDATE as usize, update.as_ptr());
                AppendMenuW(menu, MF_STRING, CMD_UNINSTALL as usize, uninstall.as_ptr());
            }
            AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, quit.as_ptr());
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            // Bắt buộc để menu tự đóng khi click ra ngoài.
            SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                null_mut(),
            );
            DestroyMenu(menu);
            cmd
        }
    }
}
