//! Tầng Windows: keyboard/mouse hook, SendInput, icon khay, nhớ chế độ theo app.

mod edit_channel;
mod foreground;
mod http;
mod inject;
pub mod setup;
mod tray;
mod user_path;

use std::cell::RefCell;
use std::ptr::null_mut;

use cua_core::{Action, BoundaryKind, Engine};
use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, ChangeWindowMessageFilterEx, DefWindowProcW, DispatchMessageW,
    EVENT_SYSTEM_FOREGROUND, GetMessageW, GetWindowThreadProcessId, HC_ACTION, KBDLLHOOKSTRUCT,
    KillTimer, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage,
    RegisterWindowMessageW, SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_CLOSE, WM_ENDSESSION, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

use crate::apps::AppModes;
use crate::keys::{self, Kind, Mods, ToggleDetector, vk};
use inject::{MAGIC, Original};
use tray::{
    CMD_OPEN_CONFIG, CMD_QUIT, CMD_TOGGLE, CMD_UNINSTALL, CMD_UPDATE, Tray, WM_SAVE_APPS,
    WM_SAVE_LEARN, WM_TRAY,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Cho phép `println!` hiện ra terminal khi chạy từ dòng lệnh (binary là GUI subsystem).
/// Trả về false nếu không có terminal cha (chạy bằng nhấp đúp, từ menu khay, Task Scheduler).
pub fn attach_console() -> bool {
    // SAFETY: không có tiền điều kiện; thất bại (không có console cha) thì bỏ qua.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

struct State {
    engine: Engine,
    vietnamese: bool,
    toggle: ToggleDetector,
    apps: AppModes,
    app: String,
    last_window: HWND,
    /// Tăng mỗi khi có reset, click chuột, đổi cửa sổ, phím ngoài hoặc lỗi injection.
    generation: u64,
    /// Định danh `(foreground_hwnd, generation)` tại thời điểm chốt Space cho Esc sau Space.
    post_space_meta: Option<(HWND, u64)>,
    /// Đang giữ phím Esc đã bị cua tiêu thụ: chặn auto-repeat cho tới khi key-up.
    esc_swallowed: bool,
    debug: bool,
}

impl State {
    fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.post_space_meta = None;
        self.engine.reset();
    }

    fn set_mode(&mut self, vietnamese: bool) {
        self.vietnamese = vietnamese;
        self.invalidate();
        if self.apps.remember(&self.app, vietnamese) {
            // Ghi file ngoài hook (hook phải trả về thật nhanh).
            if let Some(t) = TRAY.with(|t| *t.borrow()) {
                // SAFETY: gửi message không đồng bộ tới cửa sổ khay của chính tiến trình.
                unsafe { PostMessageW(t.hwnd, WM_SAVE_APPS, 0, 0) };
            }
        }
        if self.debug {
            let m = if vietnamese {
                "V (tiếng Việt)"
            } else {
                "E (English)"
            };
            println!("== chế độ: {m}  [{}]", self.app);
        }
    }

    /// Đổi cửa sổ focus → xóa bộ đệm, áp chế độ đã nhớ cho app đó.
    /// Trả về Some(chế độ) nếu chế độ thay đổi (để cập nhật icon khay).
    fn follow_foreground(&mut self) -> Option<bool> {
        let hwnd = foreground::window();
        if hwnd == self.last_window {
            return None;
        }
        self.last_window = hwnd;
        self.invalidate();
        let app = foreground::exe_name(hwnd).unwrap_or_default();
        if app == self.app {
            return None;
        }
        let mode = self.apps.mode_for(&app);
        if self.debug {
            println!("== app: {app}  → {}", if mode { "V" } else { "E" });
        }
        self.app = app;
        (mode != self.vietnamese).then(|| {
            self.vietnamese = mode;
            mode
        })
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn update_tray(vietnamese: bool) {
    if let Some(t) = TRAY.with(|t| *t.borrow()) {
        t.set(vietnamese);
    }
}

fn pressed(v: u32) -> bool {
    // SAFETY: GetAsyncKeyState chỉ đọc trạng thái phím, không có tiền điều kiện.
    unsafe { GetAsyncKeyState(v as i32) < 0 }
}

fn current_mods() -> Mods {
    // SAFETY: GetKeyState chỉ đọc trạng thái phím, không có tiền điều kiện.
    let caps = unsafe { GetKeyState(vk::CAPITAL as i32) } & 1 != 0;
    Mods {
        shift: pressed(vk::SHIFT),
        caps,
        command: pressed(vk::CONTROL)
            || pressed(vk::MENU)
            || pressed(vk::LWIN)
            || pressed(vk::RWIN),
    }
}

/// Ký tự và loại ranh giới mà phím kết thúc từ tạo ra theo layout bàn phím của app đang focus
/// (vd. Shift+2 → '@'). Không đọc được thì trả về `BoundaryKind::Unknown` (không giả Space vật lý).
fn boundary_char_and_kind(kb: &KBDLLHOOKSTRUCT, m: Mods) -> (char, BoundaryKind) {
    match kb.vkCode {
        vk::SPACE => return (' ', BoundaryKind::PhysicalSpace),
        vk::RETURN => return ('\n', BoundaryKind::OtherWhitespace),
        vk::TAB => return ('\t', BoundaryKind::OtherWhitespace),
        _ => {}
    }
    let mut state = [0u8; 256];
    if m.shift {
        state[vk::SHIFT as usize] = 0x80;
    }
    if m.caps {
        state[vk::CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 4];
    // SAFETY: `state` đủ 256 phần tử, `buf` đủ độ dài truyền vào; cờ 0x4 yêu cầu
    // ToUnicodeEx không làm thay đổi trạng thái bàn phím (dead key) của hệ thống.
    let n = unsafe {
        let thread = GetWindowThreadProcessId(foreground::window(), null_mut());
        ToUnicodeEx(
            kb.vkCode,
            kb.scanCode,
            state.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            0x4,
            GetKeyboardLayout(thread),
        )
    };
    if n == 1
        && let Some(c) = char::from_u32(buf[0] as u32).filter(|c| !c.is_ascii_alphabetic())
    {
        let kind = if c.is_whitespace() {
            BoundaryKind::OtherWhitespace
        } else {
            BoundaryKind::Punctuation
        };
        (c, kind)
    } else {
        (' ', BoundaryKind::Unknown)
    }
}

/// Kết quả xử lý 1 phím; việc gọi API (SendInput, icon khay) làm sau khi nhả `RefCell`.
struct Outcome {
    replace: Option<Action>,
    /// Yêu cầu Esc sau Space chỉ chạy trên `VerifiedRange` (không fallback SendInput).
    post_space: Option<(String, String)>,
    /// Nuốt phím không gửi thêm gì (vd. auto-repeat của Esc đã xử lý).
    swallow: bool,
    tray: Option<bool>,
    /// Hồ sơ học có thay đổi cần ghi ra `learn.tsv` ngoài hook.
    save_learn: bool,
    /// App đang focus cần sửa chữ qua message trực tiếp (Notepad Windows 11).
    edit_channel: bool,
    /// App có ô gợi ý autocomplete (trình duyệt, Excel): gõ ký tự giả trước khi xóa.
    breaker: bool,
    debug: bool,
}

/// App mà SendInput sửa chữ không ổn định, phải dùng kênh message (xem `edit_channel`).
fn needs_edit_channel(app: &str) -> bool {
    app == "notepad.exe"
}

fn handle(st: &mut State, kb: &KBDLLHOOKSTRUCT, down: bool) -> Outcome {
    let mut tray = if down { st.follow_foreground() } else { None };
    if st.toggle.event(kb.vkCode, down) {
        let v = !st.vietnamese;
        st.set_mode(v);
        tray = Some(v);
    }
    let pass = Outcome {
        replace: None,
        post_space: None,
        swallow: false,
        tray,
        save_learn: false,
        edit_channel: needs_edit_channel(&st.app),
        breaker: crate::apps::needs_autocomplete_breaker(&st.app),
        debug: st.debug,
    };
    if !down {
        if kb.vkCode == vk::ESCAPE && st.esc_swallowed {
            st.esc_swallowed = false;
            return Outcome {
                swallow: true,
                ..pass
            };
        }
        return pass;
    }
    if !st.vietnamese {
        return pass;
    }

    let mods = current_mods();
    let kind = keys::classify(kb.vkCode, mods);
    st.engine.set_caps_lock(mods.caps);
    let before = st.engine.current().to_string();
    let action = match kind {
        Kind::Letter(c) => {
            st.post_space_meta = None;
            st.engine.press(c)
        }
        Kind::Boundary => {
            let (ch, bk) = boundary_char_and_kind(kb, mods);
            let a = st.engine.press_with_boundary(ch, bk);
            if bk == BoundaryKind::PhysicalSpace && st.engine.peek_post_space_flip().is_some() {
                st.post_space_meta = Some((st.last_window, st.generation));
            } else {
                st.post_space_meta = None;
            }
            a
        }
        Kind::Backspace => {
            st.post_space_meta = None;
            st.engine.backspace()
        }
        Kind::Escape => {
            if st.esc_swallowed {
                return Outcome {
                    swallow: true,
                    ..pass
                };
            }
            // Esc sau Space: CHỈ mở trên VerifiedRange (`edit_channel`), cùng HWND & generation.
            // Generic SendInput mặc định tắt hoàn toàn (cho Esc đi tới app).
            if st.engine.current().is_empty() {
                if pass.edit_channel
                    && st.post_space_meta == Some((st.last_window, st.generation))
                    && let Some(pair) = st.engine.peek_post_space_flip()
                {
                    return Outcome {
                        post_space: Some(pair),
                        ..pass
                    };
                }
                st.post_space_meta = None;
                st.engine.discard_post_space();
                return pass;
            }
            let a = st.engine.escape();
            if !a.pass {
                st.esc_swallowed = true;
            }
            a
        }
        Kind::Reset => {
            st.invalidate();
            return pass;
        }
        Kind::Ignore => return pass,
    };
    let save_learn = !test_mode() && st.engine.take_learning_dirty();
    if st.debug {
        println!(
            "{kind:?}  {before:?} -> {:?}  | xóa {} gõ {:?} {}",
            st.engine.current(),
            action.delete,
            action.insert,
            if action.pass {
                "+ phím gốc"
            } else {
                "(nuốt phím)"
            },
        );
    }
    if action.pass && action.delete == 0 && action.insert.is_empty() {
        Outcome { save_learn, ..pass }
    } else {
        Outcome {
            replace: Some(action),
            save_learn,
            ..pass
        }
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: với WH_KEYBOARD_LL và code == HC_ACTION, lparam trỏ tới KBDLLHOOKSTRUCT
        // hợp lệ trong suốt lời gọi này.
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let msg = wparam as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        let ours = kb.dwExtraInfo == MAGIC;
        let injected = kb.flags & LLKHF_INJECTED != 0 && !test_mode();

        // Phím giả lập từ ứng dụng bên ngoài: hủy bộ đệm & ngữ cảnh vì không còn đồng bộ.
        if down && injected && !ours {
            STATE.with(|s| {
                if let Ok(mut s) = s.try_borrow_mut()
                    && let Some(st) = s.as_mut()
                {
                    st.invalidate();
                }
            });
        }

        if (down || up) && !ours && !injected {
            let outcome = STATE.with(|s| match s.try_borrow_mut() {
                Ok(mut s) => s.as_mut().map(|st| handle(st, kb, down)),
                Err(_) => None,
            });
            if let Some(o) = outcome {
                if let Some(v) = o.tray {
                    update_tray(v);
                }
                if o.save_learn
                    && let Some(t) = TRAY.with(|t| *t.borrow())
                {
                    // SAFETY: gửi message không đồng bộ tới cửa sổ khay của chính tiến trình.
                    unsafe { PostMessageW(t.hwnd, WM_SAVE_LEARN, 0, 0) };
                }
                if o.swallow {
                    return 1;
                }
                if let Some((expected, replacement)) = o.post_space {
                    let deadline = std::time::Instant::now() + edit_channel::BUDGET;
                    let res = match edit_channel::focused_edit(deadline) {
                        Some(t) => t.replace_verified(&expected, &replacement, deadline),
                        None => edit_channel::RewriteResult::Rejected,
                    };
                    match res {
                        edit_channel::RewriteResult::Applied => {
                            let save = STATE.with(|s| {
                                if let Ok(mut s) = s.try_borrow_mut()
                                    && let Some(st) = s.as_mut()
                                {
                                    st.engine.apply_post_space_flip();
                                    st.esc_swallowed = true;
                                    return !test_mode() && st.engine.take_learning_dirty();
                                }
                                false
                            });
                            if save && let Some(t) = TRAY.with(|t| *t.borrow()) {
                                // SAFETY: gửi message không đồng bộ tới cửa sổ khay của chính tiến trình.
                                unsafe { PostMessageW(t.hwnd, WM_SAVE_LEARN, 0, 0) };
                            }
                            if o.debug {
                                println!(
                                    "Esc sau Space (VerifiedRange)  {expected:?} -> {replacement:?}"
                                );
                            }
                            return 1;
                        }
                        edit_channel::RewriteResult::Rejected => {
                            // Không sửa gì trên màn hình: bỏ quyền Esc sau Space và cho Esc đi tới app.
                            STATE.with(|s| {
                                if let Ok(mut s) = s.try_borrow_mut()
                                    && let Some(st) = s.as_mut()
                                {
                                    st.post_space_meta = None;
                                    st.engine.discard_post_space();
                                }
                            });
                        }
                        edit_channel::RewriteResult::Unknown => {
                            // Trạng thái không rõ sau EM_SETSEL: nuốt Esc, reset, không retry, không học.
                            STATE.with(|s| {
                                if let Ok(mut s) = s.try_borrow_mut()
                                    && let Some(st) = s.as_mut()
                                {
                                    st.invalidate();
                                    st.esc_swallowed = true;
                                }
                            });
                            return 1;
                        }
                    }
                }
                if let Some(action) = o.replace {
                    let original = action.pass.then_some(Original {
                        vk: kb.vkCode as u16,
                        scan: kb.scanCode as u16,
                        extended: kb.flags & LLKHF_EXTENDED != 0,
                    });
                    // Một mốc thời gian chung cho cả lượt: hook luôn trả về kịp.
                    let deadline = std::time::Instant::now() + edit_channel::BUDGET;
                    let via_message = o.edit_channel
                        && edit_channel::focused_edit(deadline)
                            .is_some_and(|t| t.replace(&action.removed, &action.insert, deadline));
                    let sent_ok = if via_message {
                        original.as_ref().is_none_or(inject::send_original)
                    } else {
                        inject::send(&action, original.as_ref(), o.breaker)
                    };
                    if !sent_ok {
                        STATE.with(|s| {
                            if let Ok(mut s) = s.try_borrow_mut()
                                && let Some(st) = s.as_mut()
                            {
                                st.invalidate();
                            }
                        });
                    }
                    if o.debug && o.edit_channel {
                        let how = if via_message {
                            "EM_REPLACESEL"
                        } else {
                            "SendInput (dự phòng)"
                        };
                        println!("   ↳ gửi bằng {how}");
                    }
                    return 1;
                }
            }
        }
    }
    // SAFETY: chuyển tiếp nguyên vẹn tham số hook cho hook kế tiếp.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let msg = wparam as u32;
    if code == HC_ACTION as i32 && matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        // Click chuột có thể đã dời con trỏ: bỏ bộ đệm (cả cụm macro đang gõ dở).
        // Ctrl+Shift+Click (mở tab mới, multi-cursor) không được tính là chuyển Anh/Việt.
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut()
                && let Some(st) = s.as_mut()
            {
                if st.debug && !st.engine.current().is_empty() {
                    println!("Click  → xóa bộ đệm");
                }
                st.invalidate();
                st.toggle.cancel();
            }
        });
    }
    // SAFETY: chuyển tiếp nguyên vẹn tham số hook cho hook kế tiếp.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn foreground_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let changed = STATE.with(|s| match s.try_borrow_mut() {
        Ok(mut s) => s.as_mut().and_then(|st| st.follow_foreground()),
        Err(_) => None,
    });
    if let Some(v) = changed {
        update_tray(v);
    }
}

fn toggle_from_tray() {
    let v = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        let v = !st.vietnamese;
        st.set_mode(v);
        Some(v)
    });
    if let Some(v) = v {
        update_tray(v);
    }
}

const CONFIRM_UNINSTALL: &str = "Gỡ cua khỏi máy?\n\nSẽ dừng cua, bỏ khởi động cùng Windows, \
xóa cấu hình (gõ tắt, chế độ theo app) và file cua.exe. Windows sẽ hỏi quyền Admin.";

const TRAY_RETRY_TIMER_ID: usize = 1;
const TRAY_RETRY_MS: u32 = 1500;

thread_local! {
    static TASKBAR_CREATED: u32 = {
        let name = wide("TaskbarCreated");
        // SAFETY: chuỗi kết thúc bằng 0, sống trong suốt lời gọi.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    };
    static PENDING_NOTIFY_TAG: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn allow_taskbar_created(hwnd: HWND) {
    let msg = TASKBAR_CREATED.with(|m| *m);
    if msg != 0 {
        // SAFETY: cửa sổ chạy quyền Admin cần mở bộ lọc UIPI để nhận TaskbarCreated từ Explorer.
        unsafe {
            ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, null_mut());
        }
    }
}

fn flush_pending_notify(t: Tray, vietnamese: bool) {
    let tag = PENDING_NOTIFY_TAG.with(|p| p.borrow_mut().take());
    if let Some(tag) = tag {
        t.notify(vietnamese, "cua", &format!("Đã tự cập nhật lên {tag}."));
    }
}

fn flush_dirty_learning() {
    if test_mode() {
        return;
    }
    let dirty = STATE.with(|s| {
        s.borrow_mut()
            .as_mut()
            .is_some_and(|st| st.engine.take_learning_dirty())
    });
    if dirty {
        save_learning();
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let vietnamese = || STATE.with(|s| s.borrow().as_ref().is_none_or(|st| st.vietnamese));
    if msg == WM_SAVE_APPS {
        save_apps();
        return 0;
    }
    if msg == WM_SAVE_LEARN {
        save_learning();
        return 0;
    }
    if msg == WM_TRAY {
        match lparam as u32 {
            WM_LBUTTONUP => toggle_from_tray(),
            WM_RBUTTONUP => {
                let tray = TRAY.with(|t| *t.borrow());
                if let Some(t) = tray {
                    match t.menu(vietnamese(), setup::is_installed_copy()) {
                        CMD_TOGGLE => toggle_from_tray(),
                        CMD_OPEN_CONFIG => {
                            if let Err(e) = open_config_dir() {
                                setup::message(&format!("Không mở được thư mục cấu hình: {e}"), true);
                            }
                        }
                        // SAFETY: kết thúc vòng lặp message của luồng hiện tại.
                        CMD_QUIT => unsafe { PostQuitMessage(0) },
                        CMD_UPDATE => {
                            if let Err(e) = setup::spawn_update() {
                                setup::message(&format!("Không kiểm tra được cập nhật: {e}"), true);
                            }
                        }
                        CMD_UNINSTALL => {
                            if setup::ask(CONFIRM_UNINSTALL)
                                && let Err(e) = setup::spawn_uninstall_all()
                            {
                                setup::message(&format!("Không gỡ được: {e}"), true);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        return 0;
    }
    if msg == WM_TIMER && wparam == TRAY_RETRY_TIMER_ID {
        if let Some(t) = TRAY.with(|t| *t.borrow()) {
            let v = vietnamese();
            if t.add(v) {
                // SAFETY: đã gắn được icon khay nên hủy timer retry.
                unsafe { KillTimer(hwnd, TRAY_RETRY_TIMER_ID) };
                flush_pending_notify(t, v);
            }
        }
        return 0;
    }
    if msg == WM_CLOSE {
        // Bỏ qua WM_CLOSE gửi từ ngoài để cửa sổ ẩn nhận message khay không bị hủy ngầm.
        return 0;
    }
    if msg == WM_ENDSESSION {
        if wparam != 0 {
            flush_dirty_learning();
            // SAFETY: Windows đang đăng xuất/tắt máy → kết thúc vòng lặp sạch sẽ.
            unsafe { PostQuitMessage(0) };
        }
        return 0;
    }
    let taskbar_msg = TASKBAR_CREATED.with(|m| *m);
    if taskbar_msg != 0 && msg == taskbar_msg {
        // Explorer khởi động lại hoặc mới dựng xong taskbar sau khi đăng nhập: gắn lại icon.
        if let Some(t) = TRAY.with(|t| *t.borrow()) {
            let v = vietnamese();
            if t.add(v) {
                // SAFETY: đã gắn được icon khay nên hủy timer retry nếu còn.
                unsafe { KillTimer(hwnd, TRAY_RETRY_TIMER_ID) };
                flush_pending_notify(t, v);
            }
        }
        return 0;
    }
    // SAFETY: xử lý mặc định cho mọi message còn lại.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Chỉ bản debug: `CUA_TEST_INJECTED=1` cho hook xử lý cả phím giả lập (để script test
/// gõ tự động), dùng mutex riêng nên chạy song song được với bản đang dùng.
fn test_mode() -> bool {
    cfg!(debug_assertions) && std::env::var_os("CUA_TEST_INJECTED").is_some()
}

/// Chỉ cho chạy 1 bản: 2 hook cùng lúc sẽ bỏ dấu 2 lần.
fn single_instance() -> bool {
    let name = wide(if test_mode() {
        "Local\\cua-ime-telex-test"
    } else {
        "Local\\cua-ime-telex"
    });
    // SAFETY: chuỗi tên kết thúc bằng 0; mutex giữ tới khi tiến trình kết thúc (cố ý không đóng).
    unsafe {
        CreateMutexW(null_mut(), 0, name.as_ptr());
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// Đường dẫn file lưu lựa chọn Anh/Việt theo app (tự ghi, tách khỏi config người dùng viết tay).
pub fn apps_file() -> Result<std::path::PathBuf, String> {
    Ok(setup::config_dir()?.join("apps.toml"))
}

/// Đường dẫn file lưu hồ sơ học cá nhân (`learn.tsv`).
pub fn learn_file() -> Result<std::path::PathBuf, String> {
    Ok(setup::config_dir()?.join("learn.tsv"))
}

/// Mở thư mục cấu hình `%APPDATA%\cua\` trong File Explorer (tạo sẵn nếu chưa có).
pub fn open_config_dir() -> Result<(), String> {
    let dir = setup::config_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Ngày hiện tại dạng `YYYY-MM-DD` (UTC, không cần thêm crate ngoài).
fn today_ymd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn save_learning() {
    if test_mode() {
        return;
    }
    let Some(text) = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .and_then(|st| st.engine.export_learning_tsv())
    }) else {
        return;
    };
    let result = learn_file().and_then(|path| {
        let dir = path.parent().ok_or("đường dẫn lạ")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join("learn.tsv.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        // Trên Windows rename đè file đang có có thể lỗi nếu file đích tồn tại; xóa rồi đổi tên.
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        eprintln!("không lưu được hồ sơ học: {e}");
    }
}

fn save_apps() {
    if test_mode() {
        return;
    }
    let Some(text) = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|st| cua_core::Config::write_apps(st.apps.remembered()))
    }) else {
        return;
    };
    let result = apps_file().and_then(|path| {
        let dir = path.parent().ok_or("đường dẫn lạ")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        eprintln!("không lưu được chế độ theo app: {e}");
    }
}

pub fn run(
    debug: bool,
    config: cua_core::Config,
    saved_apps: std::collections::HashMap<String, bool>,
) -> Result<(), String> {
    if !single_instance() {
        return Err("cua đang chạy rồi (thoát bản cũ từ icon khay trước)".into());
    }
    // Dọn bản cũ còn sót sau `cua update` (lúc đó nó còn đang chạy nên chưa xóa được).
    if let Ok(dir) = setup::install_dir() {
        setup::cleanup_old_exe(&dir);
    }
    // SAFETY: lấy handle của chính module đang chạy (tham số null), luôn hợp lệ.
    let module = unsafe { GetModuleHandleW(null_mut()) };

    let tray = Tray::create(module, Some(window_proc));
    if let Some(t) = tray {
        allow_taskbar_created(t.hwnd);
        let updated_tag = setup::take_updated_marker();
        if t.add(true) {
            if let Some(tag) = updated_tag {
                t.notify(true, "cua", &format!("Đã tự cập nhật lên {tag}."));
            }
        } else {
            PENDING_NOTIFY_TAG.with(|p| *p.borrow_mut() = updated_tag);
            // SAFETY: Explorer có thể chưa dựng xong taskbar lúc mới đăng nhập; thử lại tới khi xong.
            unsafe { SetTimer(t.hwnd, TRAY_RETRY_TIMER_ID, TRAY_RETRY_MS, None) };
        }
    }
    TRAY.with(|t| *t.borrow_mut() = tray);
    let mut engine = Engine::new();
    engine.set_macros(config.macros);
    engine.set_learning_enabled(config.learning);
    let today = today_ymd();
    engine.set_today_ymd(&today);
    if config.learning
        && !test_mode()
        && let Ok(path) = learn_file()
        && let Ok(text) = std::fs::read_to_string(&path)
    {
        engine.load_learning_tsv(&text, &today);
    }
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            engine,
            vietnamese: true,
            toggle: ToggleDetector::default(),
            apps: {
                let mut a = AppModes::new(config.apps);
                a.load_saved(saved_apps);
                a
            },
            app: String::new(),
            last_window: null_mut(),
            generation: 0,
            post_space_meta: None,
            esc_swallowed: false,
            debug,
        })
    });

    // SAFETY: các hook proc có đúng chữ ký HOOKPROC và sống suốt chương trình;
    // hook gắn vào luồng hiện tại, luồng này chạy vòng lặp message bên dưới.
    let (kb_hook, mouse_hook) = unsafe {
        (
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0),
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0),
        )
    };
    // SAFETY: foreground_event có đúng chữ ký WINEVENTPROC và sống suốt chương trình;
    // WINEVENT_OUTOFCONTEXT gọi callback trên luồng này qua vòng lặp message bên dưới.
    let win_event_hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(foreground_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if kb_hook.is_null() || mouse_hook.is_null() {
        // SAFETY: gỡ các hook đã kịp cài nếu khởi tạo thất bại một phần.
        unsafe {
            if !win_event_hook.is_null() {
                UnhookWinEvent(win_event_hook);
            }
            if !kb_hook.is_null() {
                UnhookWindowsHookEx(kb_hook);
            }
            if !mouse_hook.is_null() {
                UnhookWindowsHookEx(mouse_hook);
            }
        }
        if let Some(t) = tray {
            t.remove();
        }
        return Err("không cài được keyboard/mouse hook".into());
    }
    // Tự cập nhật ngầm (luồng riêng, không đụng luồng hook). Bỏ qua khi gỡ lỗi / chạy test.
    if !debug && !test_mode() {
        setup::spawn_auto_update();
    }
    if debug {
        println!(
            "cua --debug: đang chạy. Ctrl+Shift chuyển Anh/Việt; thoát bằng menu icon khay hoặc Ctrl+C."
        );
    }

    // SAFETY: MSG là POD, khởi tạo toàn 0 là hợp lệ.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: con trỏ tới `msg` hợp lệ trong suốt vòng lặp; hwnd null = mọi message của luồng.
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        // SAFETY: `msg` vừa được GetMessageW điền dữ liệu hợp lệ.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    flush_dirty_learning();
    // SAFETY: gỡ các hook đã cài ở trên trước khi kết thúc luồng.
    unsafe {
        if !win_event_hook.is_null() {
            UnhookWinEvent(win_event_hook);
        }
        UnhookWindowsHookEx(kb_hook);
        UnhookWindowsHookEx(mouse_hook);
    }
    if let Some(t) = tray {
        t.remove();
    }
    Ok(())
}
