//! Tầng macOS: `CGEventTap`, `CGEventPost`, Accessibility `VerifiedRange`, biểu tượng Menu Bar,
//! nhớ chế độ theo Bundle ID và quản lý vòng đời `NSApplication`.

mod ax;
mod ffi;
mod foreground;
mod http;
mod inject;
pub mod setup;
mod tray;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use cua_core::{Action, BoundaryKind, Engine};

use crate::apps::{self, AppModes};
use crate::common::{self, test_mode, today_ymd};
use crate::keys::{
    self, Kind,
    mac::{MacMods, ToggleDetector, kvk},
};
use ffi::{
    AutoreleasePool, CFAbsoluteTimeGetCurrent, CFGuard, CFMachPortCreateRunLoopSource,
    CFMachPortInvalidate, CFRunLoopAddSource, CFRunLoopAddTimer, CFRunLoopGetMain,
    CFRunLoopRemoveSource, CFRunLoopRemoveTimer, CFRunLoopSourceInvalidate, CFRunLoopTimerCallBack,
    CFRunLoopTimerContext, CFRunLoopTimerCreate, CFRunLoopTimerInvalidate, CFRunLoopTimerRef,
    CGEventGetFlags, CGEventGetIntegerValueField, CGEventKeyboardGetUnicodeString, CGEventMask,
    CGEventRef, CGEventTapCreate, CGEventTapEnable, CGEventTapProxy, CGEventType, Id, Imp,
    NSApplicationActivationPolicyAccessory, NSApplicationWillTerminateNotification, Sel,
    UniCharCount, class, class_addMethod, dispatch_main, event_mask_bit, kCFAllocatorDefault,
    kCFRunLoopCommonModes, kCGEventFlagMaskAlphaShift, kCGEventFlagMaskAlternate,
    kCGEventFlagMaskCommand, kCGEventFlagMaskControl, kCGEventFlagMaskShift, kCGEventFlagsChanged,
    kCGEventKeyDown, kCGEventKeyUp, kCGEventLeftMouseDown, kCGEventOtherMouseDown,
    kCGEventRightMouseDown, kCGEventSourceUnixProcessID, kCGEventSourceUserData,
    kCGEventTapDisabledByTimeout, kCGEventTapDisabledByUserInput, kCGEventTapOptionDefault,
    kCGHIDEventTap, kCGHeadInsertEventTap, kCGKeyboardEventKeycode, kCGSessionEventTap,
    msg_send_bool_isize, msg_send_id0, msg_send_void_observer, msg_send_void0, msg_send_void1,
    nsstring, objc_allocateClassPair, objc_registerClassPair, sel,
};
use inject::Original;
use tray::{Tray, TrayAction, TrayState};

const CONFIRM_UNINSTALL: &str = "Gỡ CuaKey khỏi máy?\n\nSẽ dừng cua, bỏ khởi động cùng macOS, \
xóa cấu hình (gõ tắt, chế độ theo app) và ~/Applications/CuaKey.app.";

const PERM_POLL_SECS: f64 = 1.5;
const SIGNAL_POLL_SECS: f64 = 0.2;

const TAP_EVENTS: CGEventMask = event_mask_bit(kCGEventKeyDown)
    | event_mask_bit(kCGEventKeyUp)
    | event_mask_bit(kCGEventFlagsChanged)
    | event_mask_bit(kCGEventLeftMouseDown)
    | event_mask_bit(kCGEventRightMouseDown)
    | event_mask_bit(kCGEventOtherMouseDown);

/// Cờ báo thoát an toàn tín hiệu (đặt bởi handler `SIGTERM`/`SIGINT`, đọc trên main runloop).
static TERMINATE_REQUESTED: AtomicBool = AtomicBool::new(false);
static TERMINATE_OBSERVER_ONCE: Once = Once::new();
static UNINSTALL_PROMPT_OPEN: AtomicBool = AtomicBool::new(false);

/// Trả về `true` nếu tiến trình đang gắn với terminal tương tác.
pub fn is_tty() -> bool {
    // SAFETY: `isatty` chỉ kiểm tra các file descriptor chuẩn, không có tiền điều kiện.
    unsafe {
        ffi::isatty(ffi::STDIN_FILENO) != 0
            || ffi::isatty(ffi::STDOUT_FILENO) != 0
            || ffi::isatty(ffi::STDERR_FILENO) != 0
    }
}

/// Đường dẫn file lưu hồ sơ học cá nhân (`learn.tsv`).
pub fn learn_file() -> Result<PathBuf, String> {
    Ok(setup::config_dir()?.join("learn.tsv"))
}

/// Đường dẫn file lưu chế độ Anh/Việt theo app (`apps.toml`).
#[allow(dead_code)]
pub fn apps_file() -> Result<PathBuf, String> {
    Ok(setup::config_dir()?.join("apps.toml"))
}

/// Giữ khóa độc quyền non-blocking trên `cua.lock` (hoặc `cua-test.lock` khi `test_mode()`)
/// và ghi PID hiện tại để `setup::stop_others` dừng bản đang chạy một cách an toàn.
fn single_instance() -> Result<File, String> {
    let dir = setup::config_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("không tạo được {}: {e}", dir.display()))?;
    let name = if test_mode() {
        "cua-test.lock"
    } else {
        "cua.lock"
    };
    let path = dir.join(name);
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| format!("không mở được file khóa {}: {e}", path.display()))?;
    // SAFETY: `file.as_raw_fd()` là file descriptor hợp lệ còn mở suốt vòng đời `File`.
    let rc = unsafe { ffi::flock(file.as_raw_fd(), ffi::LOCK_EX | ffi::LOCK_NB) };
    if rc != 0 {
        return Err("cua đang chạy rồi (thoát bản cũ từ biểu tượng Menu Bar trước)".into());
    }
    let _ = file.set_len(0);
    let _ = file.seek(SeekFrom::Start(0));
    let _ = writeln!(file, "{}", std::process::id());
    let _ = file.flush();
    Ok(file)
}

/// Tác vụ ghi đĩa ngoài callback `CGEventTap`.
enum SaveJob {
    Apps(HashMap<String, bool>),
    Learn(String),
    FlushAndStop,
}

/// Luồng nền ghi `apps.toml` và `learn.tsv` nguyên tử để `tap_callback` không bao giờ chạm đĩa.
struct SaveWorker {
    tx: mpsc::Sender<SaveJob>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl SaveWorker {
    fn start(dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<SaveJob>();
        let handle = std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut pending_apps: Option<HashMap<String, bool>> = None;
                let mut pending_learn: Option<String> = None;
                let mut stop = false;

                let mut absorb = |job: SaveJob| match job {
                    SaveJob::Apps(a) => pending_apps = Some(a),
                    SaveJob::Learn(t) => pending_learn = Some(t),
                    SaveJob::FlushAndStop => stop = true,
                };
                absorb(first);
                while let Ok(next) = rx.try_recv() {
                    absorb(next);
                }

                if let Some(apps) = pending_apps
                    && let Err(e) = common::save_apps(&dir, &apps)
                {
                    eprintln!("không lưu được chế độ theo app: {e}");
                }
                if let Some(text) = pending_learn
                    && let Err(e) = common::save_learning(&dir, &text)
                {
                    eprintln!("không lưu được hồ sơ học: {e}");
                }
                if stop {
                    break;
                }
            }
        });
        Self {
            tx,
            handle: Some(handle),
        }
    }

    fn send_apps(&self, apps: HashMap<String, bool>) {
        let _ = self.tx.send(SaveJob::Apps(apps));
    }

    fn send_learn(&self, text: String) {
        let _ = self.tx.send(SaveJob::Learn(text));
    }

    fn flush_and_stop(mut self) {
        let _ = self.tx.send(SaveJob::FlushAndStop);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SaveWorker {
    fn drop(&mut self) {
        let _ = self.tx.send(SaveJob::FlushAndStop);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Bọc RAII cho `CGEventTap` + `CFRunLoopSource` gắn vào main runloop.
struct EventTap {
    port: CFGuard,
    source: CFGuard,
}

impl EventTap {
    fn attach() -> Option<Self> {
        // SAFETY: `tap_callback` có đúng chữ ký `CGEventTapCallBack` và sống suốt tiến trình;
        // `CFMachPortRef` trả về thuộc quyền sở hữu (+1) của `CFGuard`.
        let port = unsafe {
            CFGuard::from_mut(CGEventTapCreate(
                kCGHIDEventTap,
                kCGHeadInsertEventTap,
                kCGEventTapOptionDefault,
                TAP_EVENTS,
                tap_callback,
                null_mut(),
            ))
            .or_else(|| {
                CFGuard::from_mut(CGEventTapCreate(
                    kCGSessionEventTap,
                    kCGHeadInsertEventTap,
                    kCGEventTapOptionDefault,
                    TAP_EVENTS,
                    tap_callback,
                    null_mut(),
                ))
            })
        }?;

        // SAFETY: `port` là `CFMachPortRef` hợp lệ; kết quả theo Create rule thuộc `CFGuard`.
        let source = unsafe {
            CFGuard::from_mut(CFMachPortCreateRunLoopSource(
                kCFAllocatorDefault,
                port.as_mut_ptr(),
                0,
            ))
        }?;

        // SAFETY: gắn nguồn sự kiện vào main runloop trong `kCFRunLoopCommonModes` và bật tap.
        unsafe {
            let rl = CFRunLoopGetMain();
            if rl.is_null() {
                return None;
            }
            CFRunLoopAddSource(rl, source.as_mut_ptr(), kCFRunLoopCommonModes);
            CGEventTapEnable(port.as_mut_ptr(), true);
        }

        Some(Self { port, source })
    }

    fn enable(&self) {
        // SAFETY: `self.port` là `CFMachPortRef` hợp lệ còn sống trong `EventTap`.
        unsafe {
            CGEventTapEnable(self.port.as_mut_ptr(), true);
        }
    }
}

impl Drop for EventTap {
    fn drop(&mut self) {
        // SAFETY: tắt tap, gỡ nguồn sự kiện khỏi main runloop và invalidate trước khi `CFGuard` giải phóng.
        unsafe {
            CGEventTapEnable(self.port.as_mut_ptr(), false);
            let rl = CFRunLoopGetMain();
            if !rl.is_null() {
                CFRunLoopRemoveSource(rl, self.source.as_mut_ptr(), kCFRunLoopCommonModes);
            }
            CFRunLoopSourceInvalidate(self.source.as_mut_ptr());
            CFMachPortInvalidate(self.port.as_mut_ptr());
        }
    }
}

/// Bọc RAII cho `CFRunLoopTimer` chạy định kỳ trên main runloop.
struct RunLoopTimer {
    timer: CFGuard,
}

impl RunLoopTimer {
    fn start(interval_secs: f64, callback: CFRunLoopTimerCallBack) -> Option<Self> {
        let mut ctx = CFRunLoopTimerContext::default();
        // SAFETY: `callback` sống suốt vòng đời tiến trình, `ctx` hợp lệ trong suốt lời gọi
        // `CFRunLoopTimerCreate`, và đối tượng tạo ra thuộc sở hữu (+1) của `CFGuard`.
        let timer = unsafe {
            let fire_at = CFAbsoluteTimeGetCurrent() + interval_secs;
            CFGuard::from_mut(CFRunLoopTimerCreate(
                kCFAllocatorDefault,
                fire_at,
                interval_secs,
                0,
                0,
                callback,
                &raw mut ctx,
            ))
        }?;
        // SAFETY: gắn timer vào main runloop trong `kCFRunLoopCommonModes`.
        unsafe {
            let rl = CFRunLoopGetMain();
            if rl.is_null() {
                return None;
            }
            CFRunLoopAddTimer(rl, timer.as_mut_ptr(), kCFRunLoopCommonModes);
        }
        Some(Self { timer })
    }
}

impl Drop for RunLoopTimer {
    fn drop(&mut self) {
        // SAFETY: gỡ timer khỏi main runloop và invalidate trước khi `CFGuard` gọi `CFRelease`.
        unsafe {
            let rl = CFRunLoopGetMain();
            if !rl.is_null() {
                CFRunLoopRemoveTimer(rl, self.timer.as_mut_ptr(), kCFRunLoopCommonModes);
            }
            CFRunLoopTimerInvalidate(self.timer.as_mut_ptr());
        }
    }
}

struct State {
    engine: Engine,
    vietnamese: bool,
    toggle: ToggleDetector,
    apps: AppModes,
    app: String,
    last_pid: i32,
    /// Tăng mỗi khi có reset, click chuột, đổi app, phím ngoài, tap disable hoặc lỗi injection.
    generation: u64,
    /// Định danh `(frontmost_pid, generation)` tại thời điểm chốt Space cho Esc sau Space.
    post_space_meta: Option<(i32, u64)>,
    /// Đang giữ phím Esc đã bị cua tiêu thụ: chặn auto-repeat cho tới khi key-up.
    esc_swallowed: bool,
    /// Ứng dụng hiện tại đang focus vào `AXSecureTextField`.
    secure_app_focus: bool,
    /// Đánh dấu cần kiểm tra lại `AXSecureTextField` ở phím kế tiếp sau khi người dùng click hoặc
    /// bấm Tab/Return/Esc ra khỏi ô mật khẩu mà không đổi app.
    recheck_secure: bool,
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
        if !self.app.is_empty() && self.apps.remember(&self.app, vietnamese) {
            enqueue_apps(self.apps.remembered().clone());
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

    /// Đổi ứng dụng focus → xóa bộ đệm, cập nhật trạng thái ô mật khẩu và áp chế độ đã nhớ.
    /// Trả về `Some(chế độ)` nếu chế độ Anh/Việt thay đổi.
    fn follow_foreground(&mut self) -> Option<bool> {
        let front = foreground::current();
        if front.pid == self.last_pid && front.id == self.app {
            return None;
        }
        self.last_pid = front.pid;
        self.invalidate();
        self.secure_app_focus = ax::is_secure_focused();
        self.recheck_secure = false;
        if front.id == self.app {
            return None;
        }
        let mode = self.apps.mode_for(&front.id);
        if self.debug {
            println!(
                "== app: {}  → {}{}",
                front.id,
                if mode { "V" } else { "E" },
                if self.secure_app_focus {
                    " (secure)"
                } else {
                    ""
                }
            );
        }
        self.app = front.id;
        (mode != self.vietnamese).then(|| {
            self.vietnamese = mode;
            mode
        })
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    static EVENT_TAP: RefCell<Option<EventTap>> = const { RefCell::new(None) };
    static PERM_TIMER: RefCell<Option<RunLoopTimer>> = const { RefCell::new(None) };
    static SIGNAL_TIMER: RefCell<Option<RunLoopTimer>> = const { RefCell::new(None) };
    static SAVE_WORKER: RefCell<Option<SaveWorker>> = const { RefCell::new(None) };
}

fn enqueue_apps(apps: HashMap<String, bool>) {
    if test_mode() {
        return;
    }
    SAVE_WORKER.with(|w| {
        if let Ok(w) = w.try_borrow()
            && let Some(worker) = w.as_ref()
        {
            worker.send_apps(apps);
        }
    });
}

fn enqueue_learn(text: String) {
    if test_mode() {
        return;
    }
    SAVE_WORKER.with(|w| {
        if let Ok(w) = w.try_borrow()
            && let Some(worker) = w.as_ref()
        {
            worker.send_learn(text);
        }
    });
}

fn flush_dirty_learning() {
    if test_mode() {
        return;
    }
    let pending = STATE.with(|s| {
        let mut s = s.try_borrow_mut().ok()?;
        let st = s.as_mut()?;
        if st.engine.take_learning_dirty() {
            st.engine.export_learning_tsv()
        } else {
            None
        }
    });
    if let Some(text) = pending {
        enqueue_learn(text);
    }
}

fn set_tray_state(state: TrayState) {
    TRAY.with(|t| {
        if let Ok(t) = t.try_borrow()
            && let Some(tray) = t.as_ref()
        {
            tray.set_state(state);
        }
    });
}

fn update_tray_mode(vietnamese: bool) {
    let tap_active = EVENT_TAP.with(|t| t.try_borrow().is_ok_and(|g| g.is_some()));
    if tap_active {
        set_tray_state(TrayState::Mode(vietnamese));
    }
}

fn reenable_tap() {
    EVENT_TAP.with(|t| {
        if let Ok(t) = t.try_borrow()
            && let Some(tap) = t.as_ref()
        {
            tap.enable();
        }
    });
}

fn try_attach_tap() -> bool {
    if EVENT_TAP.with(|t| t.try_borrow().is_ok_and(|g| g.is_some())) {
        return true;
    }
    let Some(tap) = EventTap::attach() else {
        return false;
    };
    let replaced = EVENT_TAP.with(|t| {
        if let Ok(mut g) = t.try_borrow_mut() {
            Ok(g.replace(tap))
        } else {
            Err(tap)
        }
    });
    match replaced {
        Ok(old) => {
            drop(old);
            true
        }
        Err(unused) => {
            drop(unused);
            false
        }
    }
}

fn sync_foreground_and_tray() {
    let vietnamese = STATE.with(|s| {
        let mut s = s.try_borrow_mut().ok()?;
        let st = s.as_mut()?;
        let _ = st.follow_foreground();
        Some(st.vietnamese)
    });
    if let Some(v) = vietnamese {
        set_tray_state(TrayState::Mode(v));
    }
}

/// Đọc ký tự Unicode đơn sinh ra bởi sự kiện phím theo layout bàn phím hiện hành của macOS.
fn event_unicode(ev: CGEventRef) -> Option<char> {
    let mut len: UniCharCount = 0;
    let mut buf = [0u16; 4];
    // SAFETY: `ev` là `CGEventRef` hợp lệ trong suốt callback; `buf` đủ `buf.len()` phần tử UTF-16.
    unsafe {
        CGEventKeyboardGetUnicodeString(ev, buf.len(), &raw mut len, buf.as_mut_ptr());
    }
    let n = len.min(buf.len());
    if n == 0 {
        return None;
    }
    let mut chars = char::decode_utf16(buf[..n].iter().copied());
    let first = chars.next()?.ok()?;
    chars.next().is_none().then_some(first)
}

/// Kết quả xử lý một sự kiện phím; thao tác bơm phím / AX / cập nhật khay chạy sau khi nhả `RefCell`.
struct Outcome {
    replace: Option<Action>,
    /// Yêu cầu `Esc` sau Space chỉ chạy trên `VerifiedRange` (tuyệt đối không fallback `inject::send`).
    post_space: Option<(String, String)>,
    /// Nuốt phím không gửi thêm gì (vd. auto-repeat hoặc key-up của `Esc` đã xử lý).
    swallow: bool,
    tray: Option<bool>,
    /// Hồ sơ học `learn.tsv` cần ghi bất đồng bộ qua `SaveWorker`.
    learn_tsv: Option<String>,
    /// App có ô gợi ý autocomplete (trình duyệt, Excel): gõ ký tự giả trước khi xóa.
    breaker: bool,
    debug: bool,
}

fn handle_key(
    st: &mut State,
    keycode: u16,
    flags: u64,
    unicode: Option<char>,
    down: bool,
) -> Outcome {
    if down {
        st.toggle.on_key_down();
    }
    let tray = if down { st.follow_foreground() } else { None };
    let pass = Outcome {
        replace: None,
        post_space: None,
        swallow: false,
        tray,
        learn_tsv: None,
        breaker: apps::needs_autocomplete_breaker(&st.app),
        debug: st.debug,
    };

    if down && st.secure_app_focus && st.recheck_secure {
        st.recheck_secure = false;
        st.secure_app_focus = ax::is_secure_focused();
    }
    if ax::is_secure_input() || st.secure_app_focus {
        if down {
            st.invalidate();
            if st.secure_app_focus
                && matches!(
                    keycode,
                    kvk::TAB | kvk::RETURN | kvk::KEYPAD_ENTER | kvk::ESCAPE
                )
            {
                st.recheck_secure = true;
            }
        } else if keycode == kvk::ESCAPE && st.esc_swallowed {
            st.esc_swallowed = false;
            return Outcome {
                swallow: true,
                ..pass
            };
        }
        return pass;
    }

    if !down {
        if keycode == kvk::ESCAPE && st.esc_swallowed {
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

    let mods = MacMods {
        shift: (flags & kCGEventFlagMaskShift) != 0,
        caps: (flags & kCGEventFlagMaskAlphaShift) != 0,
        cmd: (flags & kCGEventFlagMaskCommand) != 0,
        ctrl: (flags & kCGEventFlagMaskControl) != 0,
        option: (flags & kCGEventFlagMaskAlternate) != 0,
    };
    let kind = keys::mac::classify(keycode, unicode, mods);
    st.engine.set_caps_lock(mods.caps);
    let before = st.engine.current().to_string();
    let action = match kind {
        Kind::Letter(c) => {
            st.post_space_meta = None;
            st.engine.press(c)
        }
        Kind::Boundary => {
            let (ch, bk) = keys::mac::boundary_char_and_kind(keycode, unicode);
            let a = st.engine.press_with_boundary(ch, bk);
            if bk == BoundaryKind::PhysicalSpace && st.engine.peek_post_space_flip().is_some() {
                st.post_space_meta = Some((st.last_pid, st.generation));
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
            // Esc sau Space: CHỈ mở trên allowlist VerifiedRange (`VERIFIED_RANGE_APPS`),
            // cùng PID & generation; tuyệt đối không fallback sang CGEventPost.
            if st.engine.current().is_empty() {
                if apps::is_verified_range_app(&st.app)
                    && st.post_space_meta == Some((st.last_pid, st.generation))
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

    let learn_tsv = if !test_mode() && st.engine.take_learning_dirty() {
        st.engine.export_learning_tsv()
    } else {
        None
    };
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
        Outcome { learn_tsv, ..pass }
    } else {
        Outcome {
            replace: Some(action),
            learn_tsv,
            ..pass
        }
    }
}

unsafe extern "C" fn tap_callback(
    _proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: CGEventRef,
    _user_info: *mut c_void,
) -> CGEventRef {
    if event_type == kCGEventTapDisabledByTimeout || event_type == kCGEventTapDisabledByUserInput {
        reenable_tap();
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut()
                && let Some(st) = s.as_mut()
            {
                if st.debug {
                    println!("== CGEventTap bị tắt ({event_type:#x}) → tự bật lại");
                }
                st.invalidate();
                st.toggle.cancel();
                st.esc_swallowed = false;
            }
        });
        return event;
    }

    if event.is_null() {
        return event;
    }

    // SAFETY: `event` khác null và là `CGEventRef` hợp lệ trong suốt lời gọi callback.
    let user_data = unsafe { CGEventGetIntegerValueField(event, kCGEventSourceUserData) };
    if user_data == inject::MAGIC {
        return event;
    }

    if event_type == kCGEventLeftMouseDown
        || event_type == kCGEventRightMouseDown
        || event_type == kCGEventOtherMouseDown
    {
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut()
                && let Some(st) = s.as_mut()
            {
                if st.debug && !st.engine.current().is_empty() {
                    println!("Click  → xóa bộ đệm");
                }
                st.invalidate();
                st.toggle.cancel();
                if st.secure_app_focus {
                    st.recheck_secure = true;
                }
            }
        });
        return event;
    }

    if event_type == kCGEventFlagsChanged {
        // SAFETY: `event` là `CGEventRef` hợp lệ trong suốt callback.
        let flags = unsafe { CGEventGetFlags(event) };
        let cmd = (flags & kCGEventFlagMaskCommand) != 0;
        let shift = (flags & kCGEventFlagMaskShift) != 0;
        let other = (flags & (kCGEventFlagMaskControl | kCGEventFlagMaskAlternate)) != 0;
        let toggled = STATE.with(|s| match s.try_borrow_mut() {
            Ok(mut s) => s.as_mut().and_then(|st| {
                if st.toggle.on_flags(cmd, shift, other) {
                    let _ = st.follow_foreground();
                    let v = !st.vietnamese;
                    st.set_mode(v);
                    Some(v)
                } else {
                    None
                }
            }),
            Err(_) => None,
        });
        if let Some(v) = toggled {
            update_tray_mode(v);
        }
        return event;
    }

    if event_type != kCGEventKeyDown && event_type != kCGEventKeyUp {
        return event;
    }
    let down = event_type == kCGEventKeyDown;

    // Phím giả lập từ ứng dụng bên ngoài: hủy bộ đệm & ngữ cảnh vì không còn đồng bộ.
    // SAFETY: `event` là `CGEventRef` hợp lệ trong suốt callback.
    let source_pid = unsafe { CGEventGetIntegerValueField(event, kCGEventSourceUnixProcessID) };
    if source_pid != 0 && !test_mode() {
        if down {
            STATE.with(|s| {
                if let Ok(mut s) = s.try_borrow_mut()
                    && let Some(st) = s.as_mut()
                {
                    st.invalidate();
                }
            });
        }
        return event;
    }

    // SAFETY: `event` là `CGEventRef` hợp lệ trong suốt callback.
    let (keycode, flags) = unsafe {
        (
            CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) as u16,
            CGEventGetFlags(event),
        )
    };
    let unicode = if down { event_unicode(event) } else { None };

    let outcome = STATE.with(|s| match s.try_borrow_mut() {
        Ok(mut s) => s
            .as_mut()
            .map(|st| handle_key(st, keycode, flags, unicode, down)),
        Err(_) => None,
    });

    if let Some(o) = outcome {
        if let Some(v) = o.tray {
            update_tray_mode(v);
        }
        if let Some(tsv) = o.learn_tsv {
            enqueue_learn(tsv);
        }
        if o.swallow {
            return null_mut();
        }
        if let Some((expected, replacement)) = o.post_space {
            match ax::replace_verified(&expected, &replacement) {
                ax::RewriteResult::Applied => {
                    let learn_tsv = STATE.with(|s| {
                        if let Ok(mut s) = s.try_borrow_mut()
                            && let Some(st) = s.as_mut()
                        {
                            st.engine.apply_post_space_flip();
                            st.esc_swallowed = true;
                            if !test_mode() && st.engine.take_learning_dirty() {
                                return st.engine.export_learning_tsv();
                            }
                        }
                        None
                    });
                    if let Some(tsv) = learn_tsv {
                        enqueue_learn(tsv);
                    }
                    if o.debug {
                        println!("Esc sau Space (VerifiedRange)  {expected:?} -> {replacement:?}");
                    }
                    return null_mut();
                }
                ax::RewriteResult::Rejected => {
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
                ax::RewriteResult::Unknown => {
                    // Trạng thái không rõ sau khi đặt vùng chọn AX: nuốt Esc, reset, không retry, không học.
                    STATE.with(|s| {
                        if let Ok(mut s) = s.try_borrow_mut()
                            && let Some(st) = s.as_mut()
                        {
                            st.invalidate();
                            st.esc_swallowed = true;
                        }
                    });
                    return null_mut();
                }
            }
        }
        if let Some(action) = o.replace {
            let original = action.pass.then_some(Original { keycode, flags });
            if !inject::send(&action, original.as_ref(), o.breaker) {
                STATE.with(|s| {
                    if let Ok(mut s) = s.try_borrow_mut()
                        && let Some(st) = s.as_mut()
                    {
                        st.invalidate();
                    }
                });
            }
            return null_mut();
        }
    }

    event
}

extern "C" fn on_app_activated() {
    let changed = STATE.with(|s| match s.try_borrow_mut() {
        Ok(mut s) => s.as_mut().and_then(|st| st.follow_foreground()),
        Err(_) => None,
    });
    if let Some(v) = changed {
        update_tray_mode(v);
    }
}

unsafe extern "C" fn on_perm_poll_timer(_timer: CFRunLoopTimerRef, _info: *mut c_void) {
    if !ax::is_trusted(false) {
        return;
    }
    if !try_attach_tap() {
        return;
    }
    let timer = PERM_TIMER.with(|t| t.try_borrow_mut().ok().and_then(|mut g| g.take()));
    drop(timer);
    sync_foreground_and_tray();
    let debug = STATE.with(|s| {
        s.try_borrow()
            .is_ok_and(|g| g.as_ref().is_some_and(|st| st.debug))
    });
    if debug {
        println!(
            "cua --debug: đã được cấp quyền Accessibility và gắn CGEventTap. Cmd+Shift chuyển Anh/Việt."
        );
    }
}

/// Signal handler hoàn toàn async-signal-safe: chỉ đặt cờ nguyên tử, để main runloop thoát sạch.
unsafe extern "C" fn on_posix_signal(_sig: i32) {
    TERMINATE_REQUESTED.store(true, Ordering::Release);
}

unsafe extern "C" fn on_signal_poll_timer(_timer: CFRunLoopTimerRef, _info: *mut c_void) {
    if TERMINATE_REQUESTED.swap(false, Ordering::AcqRel) {
        request_quit();
    }
}

unsafe extern "C" fn on_app_will_terminate(_this: Id, _cmd: Sel, _note: Id) {
    shutdown_cleanup(true);
}

fn observe_will_terminate(app: Id) {
    TERMINATE_OBSERVER_ONCE.call_once(|| {
        let _pool = AutoreleasePool::new();
        let nsobject = class(c"NSObject");
        let nc_cls = class(c"NSNotificationCenter");
        if nsobject.is_null() || nc_cls.is_null() {
            return;
        }
        let action_sel = sel(c"onAppWillTerminate:");
        // SAFETY: tạo lớp Objective-C `CuaAppLifecycleObserver` kế thừa `NSObject` đúng một lần,
        // gắn phương thức `onAppWillTerminate:` (`"v@:@"`), và đăng ký với
        // `NSNotificationCenter.defaultCenter` (observer sống suốt vòng đời tiến trình).
        unsafe {
            let mut cls = objc_allocateClassPair(nsobject, c"CuaAppLifecycleObserver".as_ptr(), 0);
            if !cls.is_null() {
                let imp: Imp = (on_app_will_terminate as *const ()).cast();
                let _ = class_addMethod(cls, action_sel, imp, c"v@:@".as_ptr());
                objc_registerClassPair(cls);
            } else {
                cls = class(c"CuaAppLifecycleObserver");
            }
            if cls.is_null() {
                return;
            }
            let alloc = msg_send_id0(cls, sel(c"alloc"));
            if alloc.is_null() {
                return;
            }
            let observer = msg_send_id0(alloc, sel(c"init"));
            if observer.is_null() {
                return;
            }
            let nc = msg_send_id0(nc_cls, sel(c"defaultCenter"));
            if nc.is_null() {
                return;
            }
            let mut name = NSApplicationWillTerminateNotification;
            if name.is_null() {
                name = nsstring("NSApplicationWillTerminateNotification");
            }
            if name.is_null() {
                return;
            }
            msg_send_void_observer(
                nc,
                sel(c"addObserver:selector:name:object:"),
                observer,
                action_sel,
                name,
                app,
            );
        }
    });
}

fn shutdown_cleanup(drop_tray: bool) {
    let sig_timer = SIGNAL_TIMER.with(|t| t.try_borrow_mut().ok().and_then(|mut g| g.take()));
    drop(sig_timer);

    let perm_timer = PERM_TIMER.with(|t| t.try_borrow_mut().ok().and_then(|mut g| g.take()));
    drop(perm_timer);

    let event_tap = EVENT_TAP.with(|t| t.try_borrow_mut().ok().and_then(|mut g| g.take()));
    drop(event_tap);

    flush_dirty_learning();

    let worker = SAVE_WORKER.with(|w| w.try_borrow_mut().ok().and_then(|mut g| g.take()));
    if let Some(worker) = worker {
        worker.flush_and_stop();
    }

    if drop_tray {
        let tray = TRAY.with(|t| t.try_borrow_mut().ok().and_then(|mut g| g.take()));
        drop(tray);
    }
}

fn request_quit() {
    shutdown_cleanup(false);
    let _pool = AutoreleasePool::new();
    let app_cls = class(c"NSApplication");
    if !app_cls.is_null() {
        // SAFETY: gọi `[NSApplication sharedApplication]` và `[NSApp terminate:nil]` trên luồng chính.
        unsafe {
            let app = msg_send_id0(app_cls, sel(c"sharedApplication"));
            if !app.is_null() {
                msg_send_void1(app, sel(c"terminate:"), null_mut());
            }
        }
    }
}

fn on_update_available(tag: String) {
    dispatch_main(Box::new(move || {
        TRAY.with(|t| {
            if let Ok(t) = t.try_borrow()
                && let Some(tray) = t.as_ref()
            {
                tray.set_available_update(Some(&tag));
            }
        });
    }));
}

fn spawn_error_dialog(msg: String) {
    std::thread::spawn(move || setup::message(&msg, true));
}

fn on_tray_action(action: TrayAction) {
    match action {
        TrayAction::Toggle => {
            let v = STATE.with(|s| {
                let mut s = s.try_borrow_mut().ok()?;
                let st = s.as_mut()?;
                let _ = st.follow_foreground();
                let v = !st.vietnamese;
                st.set_mode(v);
                Some(v)
            });
            if let Some(v) = v {
                update_tray_mode(v);
            }
        }
        TrayAction::OpenConfig => {
            if let Err(e) = setup::open_config_dir() {
                spawn_error_dialog(format!("Không mở được thư mục cấu hình: {e}"));
            }
        }
        TrayAction::OpenAccessibility => {
            setup::open_accessibility_settings();
        }
        TrayAction::CheckUpdate => {
            if let Err(e) = setup::spawn_update() {
                spawn_error_dialog(format!("Không kiểm tra được cập nhật: {e}"));
            }
        }
        TrayAction::Uninstall => {
            if UNINSTALL_PROMPT_OPEN
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            std::thread::spawn(|| {
                struct ResetFlag;
                impl Drop for ResetFlag {
                    fn drop(&mut self) {
                        UNINSTALL_PROMPT_OPEN.store(false, Ordering::Release);
                    }
                }
                let _guard = ResetFlag;
                if setup::ask(CONFIRM_UNINSTALL)
                    && let Err(e) = setup::spawn_uninstall_all()
                {
                    setup::message(&format!("Không gỡ được: {e}"), true);
                }
            });
        }
        TrayAction::Quit => {
            // Đẩy ra ngoài stack menu để không giải phóng `Tray` khi AppKit đang kết thúc `popUpStatusItemMenu:`.
            dispatch_main(Box::new(request_quit));
        }
    }
}

pub fn run(
    debug: bool,
    config: cua_core::Config,
    saved_apps: HashMap<String, bool>,
) -> Result<(), String> {
    let _lock = single_instance()?;
    let cfg_dir = setup::config_dir()?;

    let app = {
        let _pool = AutoreleasePool::new();
        let app_cls = class(c"NSApplication");
        if app_cls.is_null() {
            return Err("không khởi tạo được NSApplication".into());
        }
        // SAFETY: khởi tạo `NSApplication.sharedApplication` trên luồng chính và đặt
        // `NSApplicationActivationPolicyAccessory` để ẩn biểu tượng Dock.
        let app = unsafe {
            let app = msg_send_id0(app_cls, sel(c"sharedApplication"));
            if app.is_null() {
                return Err("không lấy được NSApplication.sharedApplication".into());
            }
            let _ = msg_send_bool_isize(
                app,
                sel(c"setActivationPolicy:"),
                NSApplicationActivationPolicyAccessory,
            );
            app
        };
        observe_will_terminate(app);
        app
    };

    TERMINATE_REQUESTED.store(false, Ordering::Release);
    // SAFETY: `on_posix_signal` chỉ đặt `AtomicBool` (hoàn toàn async-signal-safe).
    unsafe {
        let _ = ffi::signal(ffi::SIGTERM, on_posix_signal);
        let _ = ffi::signal(ffi::SIGINT, on_posix_signal);
    }
    let sig_timer = RunLoopTimer::start(SIGNAL_POLL_SECS, on_signal_poll_timer);
    let old_sig = SIGNAL_TIMER.with(|t| std::mem::replace(&mut *t.borrow_mut(), sig_timer));
    drop(old_sig);

    let worker = SaveWorker::start(cfg_dir);
    let old_worker = SAVE_WORKER.with(|w| w.borrow_mut().replace(worker));
    drop(old_worker);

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

    let mut apps = AppModes::new(config.apps);
    apps.load_saved(saved_apps);

    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            engine,
            vietnamese: true,
            toggle: ToggleDetector::default(),
            apps,
            app: String::new(),
            last_pid: 0,
            generation: 0,
            post_space_meta: None,
            esc_swallowed: false,
            secure_app_focus: false,
            recheck_secure: false,
            debug,
        });
    });

    let tray = Tray::create(setup::is_installed_copy(), on_tray_action);
    let old_tray = TRAY.with(|t| std::mem::replace(&mut *t.borrow_mut(), tray));
    drop(old_tray);

    foreground::observe_activation(on_app_activated);

    if ax::is_trusted(false) && try_attach_tap() {
        sync_foreground_and_tray();
        if debug {
            println!(
                "cua --debug: đang chạy. Cmd+Shift chuyển Anh/Việt; thoát bằng menu Menu Bar hoặc Ctrl+C."
            );
        }
    } else {
        if !ax::is_trusted(false) {
            let _ = ax::is_trusted(true);
        }
        set_tray_state(TrayState::WaitingPermission);
        if debug {
            println!(
                "cua --debug: đang chờ cấp quyền Accessibility (System Settings -> Privacy & Security -> Accessibility)…"
            );
        }
        let perm_timer = RunLoopTimer::start(PERM_POLL_SECS, on_perm_poll_timer);
        let old_perm = PERM_TIMER.with(|t| std::mem::replace(&mut *t.borrow_mut(), perm_timer));
        drop(old_perm);
    }

    // Chỉ kiểm tra và thông báo ở nền (không tự cài); bỏ qua khi gỡ lỗi / chạy test.
    if !debug && !test_mode() {
        setup::spawn_update_checker(on_update_available);
    }

    // SAFETY: `app` là `NSApplication.sharedApplication` hợp lệ; chạy vòng lặp sự kiện chính.
    unsafe {
        msg_send_void0(app, sel(c"run"));
    }

    shutdown_cleanup(true);
    Ok(())
}
