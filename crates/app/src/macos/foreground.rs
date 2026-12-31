//! Theo dõi ứng dụng đang focus (0-IPC) qua `NSWorkspace`.

use std::ptr::null_mut;
use std::sync::{Mutex, Once};

use super::ffi::{
    AutoreleasePool, Id, Imp, NSWorkspaceDidActivateApplicationNotification, Sel, class,
    class_addMethod, msg_send_i32_0, msg_send_id0, msg_send_void_observer, nsstring,
    nsstring_to_rust, objc_allocateClassPair, objc_registerClassPair, sel,
};

/// Ứng dụng đang ở tiền cảnh trên macOS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontApp {
    pub pid: i32,
    /// Bundle ID chữ thường (fallback về `localizedName` chữ thường nếu app CLI không có Bundle ID).
    pub id: String,
}

/// Đọc ứng dụng đang focus hiện tại từ `NSWorkspace.sharedWorkspace.frontmostApplication`.
pub fn current() -> FrontApp {
    let _pool = AutoreleasePool::new();
    let ws_cls = class(c"NSWorkspace");
    if ws_cls.is_null() {
        return FrontApp::default();
    }
    // SAFETY: `NSWorkspace` là class AppKit hợp lệ; các getter trả về đối tượng autoreleased
    // sống trong `_pool` và chỉ được đọc ngay trong phạm vi hàm này.
    unsafe {
        let ws = msg_send_id0(ws_cls, sel(c"sharedWorkspace"));
        if ws.is_null() {
            return FrontApp::default();
        }
        let app = msg_send_id0(ws, sel(c"frontmostApplication"));
        if app.is_null() {
            return FrontApp::default();
        }
        let pid = msg_send_i32_0(app, sel(c"processIdentifier"));
        let bundle_ns = msg_send_id0(app, sel(c"bundleIdentifier"));
        let id = nsstring_to_rust(bundle_ns)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let name_ns = msg_send_id0(app, sel(c"localizedName"));
                nsstring_to_rust(name_ns).filter(|s| !s.is_empty())
            })
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        FrontApp { pid, id }
    }
}

static ACTIVATION_CB: Mutex<Option<extern "C" fn()>> = Mutex::new(None);
static OBSERVER_ONCE: Once = Once::new();

unsafe extern "C" fn on_app_activated(_this: Id, _cmd: Sel, _note: Id) {
    let cb = ACTIVATION_CB.lock().ok().and_then(|g| *g);
    if let Some(cb) = cb {
        cb();
    }
}

/// Đăng ký lắng nghe `NSWorkspaceDidActivateApplicationNotification` trên notification center của
/// `NSWorkspace` để cập nhật chế độ & icon Menu Bar ngay khi chuyển cửa sổ.
pub fn observe_activation(callback: extern "C" fn()) {
    if let Ok(mut slot) = ACTIVATION_CB.lock() {
        *slot = Some(callback);
    }
    OBSERVER_ONCE.call_once(|| {
        let _pool = AutoreleasePool::new();
        let nsobject = class(c"NSObject");
        let ws_cls = class(c"NSWorkspace");
        if nsobject.is_null() || ws_cls.is_null() {
            return;
        }
        let action_sel = sel(c"onAppActivated:");
        // SAFETY: tạo lớp Objective-C nhẹ `CuaWorkspaceObserver` kế thừa `NSObject` đúng một lần,
        // gắn phương thức `onAppActivated:` với encoding `"v@:@"`, rồi đăng ký observer sống suốt
        // vòng đời tiến trình trên `NSWorkspace.sharedWorkspace.notificationCenter`.
        unsafe {
            let mut cls = objc_allocateClassPair(nsobject, c"CuaWorkspaceObserver".as_ptr(), 0);
            if !cls.is_null() {
                let imp: Imp = (on_app_activated as *const ()).cast();
                let _ = class_addMethod(cls, action_sel, imp, c"v@:@".as_ptr());
                objc_registerClassPair(cls);
            } else {
                cls = class(c"CuaWorkspaceObserver");
            }
            if cls.is_null() {
                return;
            }
            let alloc = msg_send_id0(cls, sel(c"alloc"));
            if alloc.is_null() {
                return;
            }
            // Giữ quyền sở hữu (+1) suốt vòng đời tiến trình vì NSNotificationCenter không retain observer.
            let observer = msg_send_id0(alloc, sel(c"init"));
            if observer.is_null() {
                return;
            }
            let ws = msg_send_id0(ws_cls, sel(c"sharedWorkspace"));
            if ws.is_null() {
                return;
            }
            let nc = msg_send_id0(ws, sel(c"notificationCenter"));
            if nc.is_null() {
                return;
            }
            let mut name = NSWorkspaceDidActivateApplicationNotification;
            if name.is_null() {
                name = nsstring("NSWorkspaceDidActivateApplicationNotification");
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
                null_mut(),
            );
        }
    });
}
