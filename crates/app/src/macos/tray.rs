//! Biểu tượng V / E / `!` trên Menu Bar macOS (`NSStatusBar`) và thông báo người dùng.
//!
//! Biểu tượng được vẽ trực tiếp bằng `CoreGraphics` ở độ phân giải Retina 36×36 px (hiển thị
//! 18×18 pt) để không cần kéo thêm crate ảnh/font và luôn sắc nét trên cả màn hình Retina lẫn
//! màn hình thường, nền sáng lẫn nền tối.

use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::sync::{Mutex, Once};

use super::ffi::{
    AutoreleasePool, CFGuard, CGBitmapContextCreate, CGBitmapContextCreateImage,
    CGColorSpaceCreateDeviceRGB, CGContextAddArcToPoint, CGContextAddLineToPoint,
    CGContextBeginPath, CGContextClosePath, CGContextFillEllipseInRect, CGContextFillPath,
    CGContextMoveToPoint, CGContextSetLineCap, CGContextSetLineJoin, CGContextSetLineWidth,
    CGContextSetRGBFillColor, CGContextSetRGBStrokeColor, CGContextStrokePath, CGFloat, CGPoint,
    CGRect, CGSize, Id, Imp, NSControlStateValueOff, NSControlStateValueOn, NSEventMaskLeftMouseUp,
    NSEventMaskRightMouseUp, NSEventModifierFlagControl, NSEventTypeRightMouseDown,
    NSEventTypeRightMouseUp, NSSize, NSSquareStatusItemLength, Sel, class, class_addMethod,
    kCGBitmapByteOrderDefault, kCGImageAlphaPremultipliedLast, kCGLineCapRound, kCGLineJoinRound,
    msg_send_id_cgimage_size, msg_send_id_f64, msg_send_id_sel_id, msg_send_id0, msg_send_id1,
    msg_send_isize_u64, msg_send_usize0, msg_send_void_bool, msg_send_void_isize,
    msg_send_void_sel, msg_send_void1, nsstring, objc_allocateClassPair, objc_registerClassPair,
    objc_release, objc_retain, sel,
};

const ICON_PX: usize = 36;
const ICON_PT: CGFloat = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState {
    WaitingPermission,
    Mode(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Toggle,
    OpenConfig,
    OpenAccessibility,
    CheckUpdate,
    Uninstall,
    Quit,
}

#[derive(Clone, Copy)]
enum Glyph {
    V,
    E,
    Warn,
}

/// Trạng thái chia sẻ giữa `Tray` và các callback Objective-C của `CuaTrayTarget`.
/// Không bao giờ giữ khóa này khi gọi AppKit (`popUpStatusItemMenu:`) hoặc `on_action`.
struct TrayShared {
    status_item: usize,
    target: usize,
    installed: bool,
    state: TrayState,
    available_update: Option<String>,
    on_action: fn(TrayAction),
}

static TRAY_SHARED: Mutex<Option<TrayShared>> = Mutex::new(None);
static TARGET_CLASS_ONCE: Once = Once::new();

pub struct Tray {
    status_item: Id,
    target: Id,
    icon_v: Id,
    icon_e: Id,
    icon_wait: Id,
}

impl Tray {
    /// Tạo mục Menu Bar trên `NSStatusBar.systemStatusBar`. Phải gọi trên luồng chính AppKit.
    pub fn create(installed: bool, on_action: fn(TrayAction)) -> Option<Tray> {
        let _pool = AutoreleasePool::new();
        let icon_v = create_icon(Glyph::V)?;
        let Some(icon_e) = create_icon(Glyph::E) else {
            // SAFETY: `icon_v` thuộc sở hữu (+1) vừa tạo.
            unsafe { objc_release(icon_v) };
            return None;
        };
        let Some(icon_wait) = create_icon(Glyph::Warn) else {
            // SAFETY: giải phóng hai icon vừa tạo khi bước sau thất bại.
            unsafe {
                objc_release(icon_v);
                objc_release(icon_e);
            }
            return None;
        };

        let target = create_target();
        if target.is_null() {
            // SAFETY: giải phóng các icon đã cấp phát.
            unsafe {
                objc_release(icon_v);
                objc_release(icon_e);
                objc_release(icon_wait);
            }
            return None;
        }

        let bar_cls = class(c"NSStatusBar");
        if bar_cls.is_null() {
            // SAFETY: giải phóng tài nguyên đã cấp phát.
            unsafe {
                objc_release(target);
                objc_release(icon_v);
                objc_release(icon_e);
                objc_release(icon_wait);
            }
            return None;
        }

        // SAFETY: gọi trên luồng chính AppKit bên trong `_pool`; `statusItemWithLength:` trả về
        // đối tượng autoreleased nên cần `objc_retain` để `Tray` sở hữu suốt vòng đời.
        let status_item = unsafe {
            let bar = msg_send_id0(bar_cls, sel(c"systemStatusBar"));
            if bar.is_null() {
                null_mut()
            } else {
                let raw =
                    msg_send_id_f64(bar, sel(c"statusItemWithLength:"), NSSquareStatusItemLength);
                objc_retain(raw)
            }
        };
        if status_item.is_null() {
            // SAFETY: giải phóng tài nguyên đã cấp phát.
            unsafe {
                objc_release(target);
                objc_release(icon_v);
                objc_release(icon_e);
                objc_release(icon_wait);
            }
            return None;
        }

        // SAFETY: `status_item` và `target` hợp lệ; cấu hình nút nhận cả chuột trái lẫn chuột phải.
        let button = unsafe { msg_send_id0(status_item, sel(c"button")) };
        if button.is_null() {
            // SAFETY: gỡ `status_item` khỏi `NSStatusBar` và giải phóng toàn bộ tài nguyên.
            unsafe {
                let bar = msg_send_id0(bar_cls, sel(c"systemStatusBar"));
                if !bar.is_null() {
                    msg_send_void1(bar, sel(c"removeStatusItem:"), status_item);
                }
                objc_release(status_item);
                objc_release(target);
                objc_release(icon_v);
                objc_release(icon_e);
                objc_release(icon_wait);
            }
            return None;
        }
        // SAFETY: `button` là `NSStatusBarButton` hợp lệ, `target` sống suốt vòng đời `Tray`.
        unsafe {
            msg_send_void1(button, sel(c"setTarget:"), target);
            msg_send_void_sel(button, sel(c"setAction:"), sel(c"onStatusClick:"));
            let _ = msg_send_isize_u64(
                button,
                sel(c"sendActionOn:"),
                NSEventMaskLeftMouseUp | NSEventMaskRightMouseUp,
            );
        }

        let initial_state = TrayState::Mode(true);
        if let Ok(mut guard) = TRAY_SHARED.lock() {
            *guard = Some(TrayShared {
                status_item: status_item as usize,
                target: target as usize,
                installed,
                state: initial_state,
                available_update: None,
                on_action,
            });
        }

        let tray = Tray {
            status_item,
            target,
            icon_v,
            icon_e,
            icon_wait,
        };
        tray.set_state(initial_state);
        Some(tray)
    }

    /// Cập nhật biểu tượng và tooltip trên Menu Bar theo trạng thái hiện tại.
    pub fn set_state(&self, state: TrayState) {
        if let Ok(mut guard) = TRAY_SHARED.lock()
            && let Some(shared) = guard.as_mut()
        {
            shared.state = state;
        }
        let (img, tip) = match state {
            TrayState::WaitingPermission => (
                self.icon_wait,
                concat!(
                    "CuaKey v",
                    env!("CARGO_PKG_VERSION"),
                    " — Chờ cấp quyền Accessibility"
                ),
            ),
            TrayState::Mode(true) => (
                self.icon_v,
                concat!("CuaKey v", env!("CARGO_PKG_VERSION"), " — Tiếng Việt (⌘⇧)"),
            ),
            TrayState::Mode(false) => (
                self.icon_e,
                concat!("CuaKey v", env!("CARGO_PKG_VERSION"), " — English (⌘⇧)"),
            ),
        };

        let _pool = AutoreleasePool::new();
        // SAFETY: `self.status_item` và `img` là đối tượng AppKit sở hữu hợp lệ; `_pool` sống suốt lời gọi.
        unsafe {
            let button = msg_send_id0(self.status_item, sel(c"button"));
            if !button.is_null() {
                msg_send_void1(button, sel(c"setImage:"), img);
                let tip_ns = nsstring(tip);
                if !tip_ns.is_null() {
                    msg_send_void1(button, sel(c"setToolTip:"), tip_ns);
                }
            }
        }
    }

    /// Ghi nhận thẻ phiên bản mới tìm được ở nền để đổi nhãn mục cập nhật thành `"Cập nhật lên {tag}…"`.
    pub fn set_available_update(&self, tag: Option<&str>) {
        if let Ok(mut guard) = TRAY_SHARED.lock()
            && let Some(shared) = guard.as_mut()
        {
            shared.available_update = tag.map(ToOwned::to_owned);
        }
    }

    /// Dựng và bật `NSMenu` ngay dưới biểu tượng Menu Bar.
    #[allow(dead_code)]
    pub fn show_menu(&self) {
        popup_menu();
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Ok(mut guard) = TRAY_SHARED.lock() {
            *guard = None;
        }
        let _pool = AutoreleasePool::new();
        let bar_cls = class(c"NSStatusBar");
        // SAFETY: ngắt kết nối `button -> target`, gỡ `status_item` khỏi `NSStatusBar`,
        // rồi giải phóng toàn bộ đối tượng sở hữu (+1).
        unsafe {
            let button = msg_send_id0(self.status_item, sel(c"button"));
            if !button.is_null() {
                msg_send_void1(button, sel(c"setTarget:"), null_mut());
                msg_send_void_sel(button, sel(c"setAction:"), null_mut());
            }
            if !bar_cls.is_null() {
                let bar = msg_send_id0(bar_cls, sel(c"systemStatusBar"));
                if !bar.is_null() {
                    msg_send_void1(bar, sel(c"removeStatusItem:"), self.status_item);
                }
            }
            objc_release(self.status_item);
            objc_release(self.target);
            objc_release(self.icon_v);
            objc_release(self.icon_e);
            objc_release(self.icon_wait);
        }
    }
}

/// Hiển thị thông báo hệ thống macOS qua `/usr/bin/osascript` (đã thoát chuỗi an toàn).
pub fn notify(title: &str, text: &str) {
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        crate::common::escape_applescript(text),
        crate::common::escape_applescript(title),
    );
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Tạo `NSImage` sở hữu (+1) kích thước 18×18 pt từ bitmap Retina 36×36 px vẽ bằng CoreGraphics.
fn create_icon(glyph: Glyph) -> Option<Id> {
    // SAFETY: `CGColorSpaceCreateDeviceRGB` trả đối tượng sở hữu (+1), giải phóng qua `CFGuard`.
    let space = unsafe { CFGuard::from_mut(CGColorSpaceCreateDeviceRGB()) }?;
    // SAFETY: truyền `null_mut()` cho `data` (macOS 10.6+) để CoreGraphics tự cấp phát và quản lý
    // vùng đệm RGBA 8-bit premultiplied đã xóa về 0, tránh mọi phụ thuộc vòng đời bộ đệm thủ công.
    let ctx = unsafe {
        CFGuard::from_mut(CGBitmapContextCreate(
            null_mut(),
            ICON_PX,
            ICON_PX,
            8,
            ICON_PX * 4,
            space.as_mut_ptr(),
            kCGImageAlphaPremultipliedLast | kCGBitmapByteOrderDefault,
        ))
    }?;

    let (r, g, b) = match glyph {
        Glyph::V => (1.0, 0x6A as CGFloat / 255.0, 0x3D as CGFloat / 255.0), // #FF6A3D
        Glyph::E => (
            0x6B as CGFloat / 255.0,
            0x72 as CGFloat / 255.0,
            0x80 as CGFloat / 255.0,
        ), // #6B7280
        Glyph::Warn => (
            0xD9 as CGFloat / 255.0,
            0x77 as CGFloat / 255.0,
            0x06 as CGFloat / 255.0,
        ), // #D97706
    };

    // SAFETY: `ctx` là `CGContextRef` hợp lệ; các tọa độ đều nằm trong canvas 36×36 px (gốc dưới-trái).
    unsafe {
        let c = ctx.as_mut_ptr();
        // Hình vuông bo góc 32×32 px (lề 2 px mỗi cạnh, bán kính bo 7 px).
        let (x0, y0, x1, y1, rad) = (2.0, 2.0, 34.0, 34.0, 7.0);
        CGContextSetRGBFillColor(c, r, g, b, 1.0);
        CGContextBeginPath(c);
        CGContextMoveToPoint(c, x0 + rad, y0);
        CGContextAddArcToPoint(c, x1, y0, x1, y1, rad);
        CGContextAddArcToPoint(c, x1, y1, x0, y1, rad);
        CGContextAddArcToPoint(c, x0, y1, x0, y0, rad);
        CGContextAddArcToPoint(c, x0, y0, x1, y0, rad);
        CGContextClosePath(c);
        CGContextFillPath(c);

        // Nét chữ màu trắng sắc nét, đầu và góc bo tròn.
        CGContextSetRGBStrokeColor(c, 1.0, 1.0, 1.0, 1.0);
        CGContextSetRGBFillColor(c, 1.0, 1.0, 1.0, 1.0);
        CGContextSetLineCap(c, kCGLineCapRound);
        CGContextSetLineJoin(c, kCGLineJoinRound);

        match glyph {
            Glyph::V => {
                CGContextSetLineWidth(c, 4.6);
                CGContextBeginPath(c);
                CGContextMoveToPoint(c, 10.4, 25.2);
                CGContextAddLineToPoint(c, 18.0, 10.4);
                CGContextAddLineToPoint(c, 25.6, 25.2);
                CGContextStrokePath(c);
            }
            Glyph::E => {
                CGContextSetLineWidth(c, 4.2);
                CGContextBeginPath(c);
                CGContextMoveToPoint(c, 24.0, 25.2);
                CGContextAddLineToPoint(c, 12.6, 25.2);
                CGContextAddLineToPoint(c, 12.6, 10.8);
                CGContextAddLineToPoint(c, 24.0, 10.8);
                CGContextMoveToPoint(c, 12.6, 18.0);
                CGContextAddLineToPoint(c, 22.0, 18.0);
                CGContextStrokePath(c);
            }
            Glyph::Warn => {
                CGContextSetLineWidth(c, 4.4);
                CGContextBeginPath(c);
                CGContextMoveToPoint(c, 18.0, 26.2);
                CGContextAddLineToPoint(c, 18.0, 17.2);
                CGContextStrokePath(c);
                CGContextFillEllipseInRect(
                    c,
                    CGRect {
                        origin: CGPoint { x: 15.6, y: 8.1 },
                        size: CGSize {
                            width: 4.8,
                            height: 4.8,
                        },
                    },
                );
            }
        }
    }

    // SAFETY: `CGBitmapContextCreateImage` sao chép bitmap sang `CGImage` bất biến (+1 retain).
    let cg_img = unsafe { CFGuard::from_mut(CGBitmapContextCreateImage(ctx.as_mut_ptr())) }?;
    let nsimage_cls = class(c"NSImage");
    if nsimage_cls.is_null() {
        return None;
    }
    // SAFETY: `alloc` + `initWithCGImage:size:` trả về `NSImage` sở hữu (+1); giữ nguyên màu gốc.
    let img = unsafe {
        let alloc = msg_send_id0(nsimage_cls, sel(c"alloc"));
        if alloc.is_null() {
            return None;
        }
        let init = msg_send_id_cgimage_size(
            alloc,
            sel(c"initWithCGImage:size:"),
            cg_img.as_mut_ptr(),
            NSSize {
                width: ICON_PT,
                height: ICON_PT,
            },
        );
        if !init.is_null() {
            msg_send_void_bool(init, sel(c"setTemplate:"), false);
        }
        init
    };
    (!img.is_null()).then_some(img)
}

fn dispatch_action(action: TrayAction) {
    let cb = TRAY_SHARED
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.on_action));
    if let Some(cb) = cb {
        cb(action);
    }
}

/// Dựng `NSMenu` động theo trạng thái hiện tại và bật dưới `status_item`.
fn popup_menu() {
    let snapshot = TRAY_SHARED.lock().ok().and_then(|g| {
        g.as_ref().map(|s| {
            (
                s.status_item as Id,
                s.target as Id,
                s.installed,
                s.state,
                s.available_update.clone(),
            )
        })
    });
    let Some((status_item, target, installed, state, available_update)) = snapshot else {
        return;
    };
    if status_item.is_null() || target.is_null() {
        return;
    }

    let _pool = AutoreleasePool::new();
    let menu_cls = class(c"NSMenu");
    let item_cls = class(c"NSMenuItem");
    if menu_cls.is_null() || item_cls.is_null() {
        return;
    }

    // SAFETY: gọi trên luồng chính AppKit trong `_pool`; mọi `NSMenuItem` khởi tạo bằng `alloc`
    // đều được `objc_release` ngay sau khi `menu` giữ tham chiếu (`addItem:`), và `menu` được
    // giải phóng sau khi `popUpStatusItemMenu:` kết thúc.
    unsafe {
        let menu_alloc = msg_send_id0(menu_cls, sel(c"alloc"));
        if menu_alloc.is_null() {
            return;
        }
        let empty_ns = nsstring("");
        if empty_ns.is_null() {
            objc_release(menu_alloc);
            return;
        }
        let menu = msg_send_id1(menu_alloc, sel(c"initWithTitle:"), empty_ns);
        if menu.is_null() {
            return;
        }
        msg_send_void_bool(menu, sel(c"setAutoenablesItems:"), false);

        // 1. Tiêu đề phiên bản (không bấm được).
        add_menu_item(
            menu,
            item_cls,
            concat!("CuaKey v", env!("CARGO_PKG_VERSION")),
            None,
            null_mut(),
            false,
            false,
        );
        add_separator(menu, item_cls);

        // 2. Cấp quyền Accessibility (khi đang chờ) hoặc chuyển chế độ Tiếng Việt (⌘⇧).
        match state {
            TrayState::WaitingPermission => {
                add_menu_item(
                    menu,
                    item_cls,
                    "Cấp quyền Accessibility…",
                    Some(sel(c"onOpenAccessibility:")),
                    target,
                    true,
                    false,
                );
            }
            TrayState::Mode(vietnamese) => {
                add_menu_item(
                    menu,
                    item_cls,
                    "Tiếng Việt (⌘⇧)",
                    Some(sel(c"onToggle:")),
                    target,
                    true,
                    vietnamese,
                );
            }
        }
        add_menu_item(
            menu,
            item_cls,
            "Mở thư mục cấu hình…",
            Some(sel(c"onOpenConfig:")),
            target,
            true,
            false,
        );
        add_separator(menu, item_cls);

        // 3. Mục cập nhật & gỡ cài đặt (chỉ hiện khi đang chạy bản đã cài).
        if installed {
            let update_label = match available_update.as_deref() {
                Some(tag) => format!("Cập nhật lên {tag}…"),
                None => "Kiểm tra cập nhật…".to_string(),
            };
            add_menu_item(
                menu,
                item_cls,
                &update_label,
                Some(sel(c"onCheckUpdate:")),
                target,
                true,
                false,
            );
            add_menu_item(
                menu,
                item_cls,
                "Gỡ cài đặt cua…",
                Some(sel(c"onUninstall:")),
                target,
                true,
                false,
            );
        }

        // 4. Thoát.
        add_menu_item(
            menu,
            item_cls,
            "Thoát cua",
            Some(sel(c"onQuit:")),
            target,
            true,
            false,
        );

        msg_send_void1(status_item, sel(c"popUpStatusItemMenu:"), menu);
        objc_release(menu);
    }
}

/// # Safety
/// `menu` phải là `NSMenu` hợp lệ, `item_cls` là class `NSMenuItem`, và phải gọi trong [`AutoreleasePool`].
unsafe fn add_separator(menu: Id, item_cls: Id) {
    // SAFETY: `separatorItem` trả về `NSMenuItem` autoreleased; `addItem:` retain nó vào `menu`.
    unsafe {
        let sep = msg_send_id0(item_cls, sel(c"separatorItem"));
        if !sep.is_null() {
            msg_send_void1(menu, sel(c"addItem:"), sep);
        }
    }
}

/// # Safety
/// `menu` là `NSMenu` hợp lệ, `item_cls` là class `NSMenuItem`, `target` là `NSObject` hợp lệ
/// (hoặc null khi `action` là `None`), và phải gọi trong [`AutoreleasePool`].
unsafe fn add_menu_item(
    menu: Id,
    item_cls: Id,
    title: &str,
    action: Option<Sel>,
    target: Id,
    enabled: bool,
    checked: bool,
) {
    // SAFETY: cấp phát `NSMenuItem` (+1), cấu hình thuộc tính, thêm vào `menu` rồi giải phóng bản giữ cục bộ.
    unsafe {
        let alloc = msg_send_id0(item_cls, sel(c"alloc"));
        if alloc.is_null() {
            return;
        }
        let title_ns = nsstring(title);
        let empty_ns = nsstring("");
        if title_ns.is_null() || empty_ns.is_null() {
            objc_release(alloc);
            return;
        }
        let item = msg_send_id_sel_id(
            alloc,
            sel(c"initWithTitle:action:keyEquivalent:"),
            title_ns,
            action.unwrap_or(null_mut()),
            empty_ns,
        );
        if item.is_null() {
            return;
        }
        if !target.is_null() {
            msg_send_void1(item, sel(c"setTarget:"), target);
        }
        msg_send_void_bool(item, sel(c"setEnabled:"), enabled);
        msg_send_void_isize(
            item,
            sel(c"setState:"),
            if checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            },
        );
        msg_send_void1(menu, sel(c"addItem:"), item);
        objc_release(item);
    }
}

unsafe extern "C" fn on_status_click(_this: Id, _cmd: Sel, _sender: Id) {
    let _pool = AutoreleasePool::new();
    let mut open_menu = false;
    let app_cls = class(c"NSApplication");
    if !app_cls.is_null() {
        // SAFETY: đọc `NSApp.currentEvent` trên luồng chính bên trong `_pool`.
        unsafe {
            let app = msg_send_id0(app_cls, sel(c"sharedApplication"));
            if !app.is_null() {
                let ev = msg_send_id0(app, sel(c"currentEvent"));
                if !ev.is_null() {
                    let ev_type = msg_send_usize0(ev, sel(c"type"));
                    let mods = msg_send_usize0(ev, sel(c"modifierFlags"));
                    open_menu = ev_type == NSEventTypeRightMouseUp
                        || ev_type == NSEventTypeRightMouseDown
                        || (mods & NSEventModifierFlagControl) != 0;
                }
            }
        }
    }

    if open_menu {
        popup_menu();
        return;
    }

    let state = TRAY_SHARED
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.state));
    match state {
        Some(TrayState::WaitingPermission) => dispatch_action(TrayAction::OpenAccessibility),
        Some(TrayState::Mode(_)) => dispatch_action(TrayAction::Toggle),
        None => {}
    }
}

unsafe extern "C" fn on_toggle(_this: Id, _cmd: Sel, _sender: Id) {
    dispatch_action(TrayAction::Toggle);
}

unsafe extern "C" fn on_open_config(_this: Id, _cmd: Sel, _sender: Id) {
    dispatch_action(TrayAction::OpenConfig);
}

unsafe extern "C" fn on_open_accessibility(_this: Id, _cmd: Sel, _sender: Id) {
    dispatch_action(TrayAction::OpenAccessibility);
}

unsafe extern "C" fn on_check_update(_this: Id, _cmd: Sel, _sender: Id) {
    dispatch_action(TrayAction::CheckUpdate);
}

unsafe extern "C" fn on_uninstall(_this: Id, _cmd: Sel, _sender: Id) {
    dispatch_action(TrayAction::Uninstall);
}

unsafe extern "C" fn on_quit(_this: Id, _cmd: Sel, _sender: Id) {
    dispatch_action(TrayAction::Quit);
}

/// Đăng ký lớp Objective-C nhẹ `CuaTrayTarget` (một lần duy nhất) và khởi tạo một thực thể (+1).
fn create_target() -> Id {
    TARGET_CLASS_ONCE.call_once(|| {
        let nsobject = class(c"NSObject");
        if nsobject.is_null() {
            return;
        }
        // SAFETY: tạo lớp `CuaTrayTarget` kế thừa `NSObject`, gắn đầy đủ các selector chữ ký `"v@:@"`
        // khớp với `unsafe extern "C" fn(Id, Sel, Id)`, rồi đăng ký với runtime Objective-C.
        unsafe {
            let cls = objc_allocateClassPair(nsobject, c"CuaTrayTarget".as_ptr(), 0);
            if cls.is_null() {
                return;
            }
            let methods: [(&std::ffi::CStr, unsafe extern "C" fn(Id, Sel, Id)); 7] = [
                (c"onStatusClick:", on_status_click),
                (c"onToggle:", on_toggle),
                (c"onOpenConfig:", on_open_config),
                (c"onOpenAccessibility:", on_open_accessibility),
                (c"onCheckUpdate:", on_check_update),
                (c"onUninstall:", on_uninstall),
                (c"onQuit:", on_quit),
            ];
            for (name, func) in methods {
                let imp: Imp = (func as *const ()).cast();
                let _ = class_addMethod(cls, sel(name), imp, c"v@:@".as_ptr());
            }
            objc_registerClassPair(cls);
        }
    });

    let cls = class(c"CuaTrayTarget");
    if cls.is_null() {
        return null_mut();
    }
    // SAFETY: `CuaTrayTarget` là lớp con hợp lệ của `NSObject`; trả về đối tượng sở hữu (+1).
    unsafe {
        let alloc = msg_send_id0(cls, sel(c"alloc"));
        if alloc.is_null() {
            return null_mut();
        }
        msg_send_id0(alloc, sel(c"init"))
    }
}
