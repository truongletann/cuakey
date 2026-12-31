# Thiết kế hỗ trợ macOS cho CuaKey (`cua`)

**Ngày:** 2026-12-30  
**Phạm vi:** Thêm tầng hệ điều hành macOS vào repo `cuakey` hiện tại (song song với tầng Windows), dùng lại 100% `crates/core` và `crates/release`.

---

## 1. Mục tiêu & Lý do

CuaKey hiện hoạt động ổn định trên Windows 10/11 với bộ gõ Telex song ngữ Việt–Anh Level 2, không gạch chân preedit, gọn nhẹ (~510 KB). Mục tiêu của thiết kế này là mang trải nghiệm tương đương sang **macOS (Apple Silicon & Intel)** ngay trong cùng workspace Rust mà **không viết lại engine** và **không làm ảnh hưởng bản Windows**.

### Mục tiêu (Goals)
- **Tương đương tính năng với Windows:**
  - Gõ thẳng không gạch chân (Direct Input), dùng nguyên [`crates/core`](../../../crates/core) (Telex Level 2, từ điển tĩnh, ngữ cảnh 2 từ trái, `Esc` lật hai chiều, `learn.tsv`, `config.toml`, `[macros]`, `[apps]`, `[learning]`).
  - Icon `V`/`E` trên Menu Bar macOS (không hiện icon Dock), click trái đổi Anh↔Việt, click phải (hoặc Ctrl+click) mở menu (phiên bản, bật/tắt Tiếng Việt, mở thư mục cấu hình, kiểm tra cập nhật, gỡ cài đặt, thoát).
  - Phím tắt chuyển Anh/Việt: **`Cmd+Shift` bấm rồi nhả** (không xen phím/click nào khác), không đụng `Cmd+Shift+P/F/K…` hay `Cmd+Shift+Click`.
  - Nhớ chế độ Anh/Việt theo ứng dụng đang focus (`apps.toml`), nhận diện bằng Bundle ID macOS; mặc định **E** ở IDE/Terminal và **V** ở trình duyệt/chat.
  - Chống nuốt chữ thanh địa chỉ trình duyệt & Excel (Chrome, Safari, Edge, Brave, Arc, Firefox, Opera, Vivaldi, Zen, Excel).
  - Tự bỏ qua ô mật khẩu native (`IsSecureEventInputEnabled` khi gõ + `AXSecureTextField` khi đổi app và trước thao tác AX, khớp `cua-level2-spec-v1.md` §2.2).
  - Hỗ trợ `Esc` sau Space (`VerifiedRange`) trên các app native AppKit xác minh được vùng UTF-16 qua Accessibility API (`TextEdit`, `Notes`, `Mail`).
  - Đầy đủ CLI: `cua`, `cua --debug`, `cua install`, `cua uninstall [--all]`, `cua update [--check]`, `cua learn [--clear]`, `cua --version`, `cua --help`.
  - Cài 1 dòng lệnh (`scripts/install.sh`), tự chạy khi đăng nhập (`LaunchAgent`), cập nhật có xác thực chữ ký `ed25519` bằng cùng khóa công khai nhúng trong [`crates/app/src/update.rs`](../../../crates/app/src/update.rs).
- **Giữ bản chất siêu nhẹ:** không kéo các crate nặng (`winit`, `tray-icon`, `objc2-app-kit`, `reqwest`, `tokio`, `serde`, `clap`). Mục tiêu < 1 MB mỗi kiến trúc, giới hạn cứng < 2 MB cho binary phát hành (universal `arm64` + `x86_64`).
- **Tự động build & kiểm tra macOS trên CI:** thêm workflow GitHub Actions chạy trên `macos` runner (vì môi trường phát triển hiện tại là Linux).

### Ngoài phạm vi (Non-Goals)
- Không làm Input Method theo `InputMethodKit` (`~/Library/Input Methods/`).
- Không tạo cửa sổ GUI cài đặt.
- Không ký Apple Developer ID / notarization (đòi hỏi tài khoản Apple Developer trả phí \$99/năm); dùng ad-hoc signing ổn định với cố định Bundle ID và hướng dẫn rõ việc cấp quyền Accessibility.
- Không phát hiện riêng các bảng nổi không kích hoạt app (non-activating overlays như Spotlight, Raycast, Alfred) trong bản này để giữ đường theo dõi foreground 0-IPC (`NSWorkspace`); có thể bổ sung sau nếu cần.
- Không thay đổi luật gõ trong `crates/core` hay hành vi bản Windows.
- Không triển khai Linux / Android trong đợt này.

### Tiêu chí chống thất bại (Anti-Goals)
- Làm hỏng build, clippy hoặc test trên Windows.
- Phình binary vượt giới hạn cứng 2 MB hoặc thêm dependency không giải trình dung lượng.
- Lặp vô hạn do `CGEventTap` bắt lại chính phím mình vừa bơm ra.
- Làm kẹt phím bổ trợ (vd. gửi Backspace mang theo cờ `Shift` khi gõ chữ hoa) hoặc kích nhầm `Cmd+Shift` khi dùng tổ hợp phím IDE.
- Chặn luồng `CGEventTap` (gây macOS vô hiệu hóa tap vì timeout) bằng thao tác ghi đĩa hay hỏi mạng đồng bộ.
- Gây vòng lặp `launchd` khởi động lại liên tục + bung hộp thoại khi thiếu quyền Accessibility.
- Đọc hoặc sửa nội dung ô mật khẩu, hoặc fallback xóa mù khi `Esc` sau Space không xác minh được vùng chữ.

---

## 2. Ràng buộc kỹ thuật

- **Môi trường hiện tại là Linux (`x86_64-unknown-linux-gnu`):** các unit test logic thuần (`crates/core`, `keys`, `apps`, `install`, `update`) chạy trực tiếp tại máy phát triển; biên dịch, `clippy`, test macOS và ghép binary universal chạy qua GitHub Actions `macos` runner; kiểm thử gõ thực tế thực hiện trên máy Mac thật.
- **Quyền Accessibility (TCC) trên macOS:** `CGEventTap` ở chế độ sửa/nuốt sự kiện yêu cầu người dùng bật quyền Accessibility cho `CuaKey` một lần trong *System Settings → Privacy & Security → Accessibility*. Vì dùng ad-hoc signature (không có Developer ID), một số phiên bản macOS có thể yêu cầu gạt lại quyền sau khi `cua update` thay binary mới — app phải phát hiện sớm thiếu quyền khi khởi động, giữ trạng thái chờ trên Menu Bar và tự động gắn tap ngay khi được cấp quyền.
- **Quy tắc repo (`CLAUDE.md`):**
  - `unsafe` chỉ nằm trong `crates/app` (tầng OS adapter), mỗi khối có comment `// SAFETY: ...`.
  - Mọi `cargo test --workspace` và `cargo clippy --workspace --all-targets -- -D warnings` phải pass.
  - Không copy/port code từ repo GPL-3.0 (`OpenKey`, `cay`, `VKey`, `ibus-bamboo`).

---

## 3. Các hướng đã cân nhắc (Approaches)

| Hướng | Mô tả ngắn | Đánh đổi |
|---|---|---|
| **Hướng 1 (Đã chọn):** `CGEventTap` + Single Binary tự gói `~/Applications/CuaKey.app` khi `cua install` | Thêm `crates/app/src/macos/` dùng `CGEventTap` (Direct Input) + `NSStatusBar`. Phát hành 1 file binary duy nhất `cua-macos-universal` (+ `.sig`); khi chạy `cua install` tự dựng bundle `~/Applications/CuaKey.app` (`Info.plist` + icon `.icns` + `LSUIElement=true`), symlink CLI `cua`, cài `LaunchAgent`. | Cần bật quyền Accessibility 1 lần (và có thể cần gạt lại sau update do không có Apple Developer ID). Đổi lại: gõ thẳng 100% giống Windows, hiện đúng tên & icon **CuaKey** trong Privacy & Applications, không nháy icon Dock, giữ nguyên quy trình ký 1 file của `cua-release`. |
| **Hướng 2:** `CGEventTap` + Binary CLI trần (`~/.local/bin/cua`) | Ruột như Hướng 1 nhưng không tạo `.app`, `LaunchAgent` chạy thẳng binary trần. | Ít code cài đặt hơn một chút, nhưng mục Accessibility hiện file Unix trần không icon/tên app, không mở được từ Spotlight/Applications và dễ nháy icon Dock lúc khởi động. |
| **Hướng 3:** `InputMethodKit` (`~/Library/Input Methods/`) | Bộ gõ hệ thống của macOS trong *Keyboard → Input Sources*. | Không cần quyền Accessibility, nhưng **bắt buộc có gạch chân preedit** (phá trải nghiệm Direct Input của CuaKey), khó giữ phím tắt `Cmd+Shift` & per-app state kiểu CuaKey, và phức tạp hơn hẳn về kiến trúc bridge. |

---

## 4. Thiết kế chi tiết

### 4.1 Phần người dùng đã chốt
- Kiến trúc theo **Hướng 1** (`crates/app/src/macos/` song song với `crates/app/src/win/`, dùng lại nguyên `crates/core`).
- Phím chuyển Anh/Việt mặc định trên macOS: **`Cmd+Shift`** (bấm rồi nhả, không xen phím/click).
- Cập nhật nền trên macOS: **kiểm tra định kỳ và chỉ thông báo** (không tự cài ngầm để tránh ad-hoc signing làm mất quyền Accessibility giữa buổi làm việc); người dùng chủ động cập nhật qua mục menu hoặc `cua update`.

### 4.2 Các quyết định thiết kế đề xuất (cần kiểm khi duyệt)
- **Định dạng phát hành macOS:** 1 file **Universal Binary** `cua-macos-universal` (gộp `aarch64-apple-darwin` + `x86_64-apple-darwin` bằng `lipo`) kèm chữ ký `cua-macos-universal.sig`. Lý do: quy trình phát hành giống hệt `cua.exe` (chỉ ký 1 file), dùng được cho mọi máy Mac kể cả Rosetta, dung lượng ước tính ~1.1–1.4 MB (dưới giới hạn cứng 2 MB).
- **0 dependency Cargo mới cho macOS:** Gọi trực tiếp Apple system frameworks (`CoreGraphics`, `CoreFoundation`, `ApplicationServices`, `AppKit`, `Carbon`, `libobjc`) qua `extern "C"` tối giản và tải HTTPS qua `/usr/bin/curl` (TLS + proxy của hệ điều hành). Lý do: không phình binary, thời gian biên dịch nhanh, giữ đúng triết lý tối giản của CuaKey.
- **Vị trí cài đặt không cần `sudo`:**
  - App bundle: `~/Applications/CuaKey.app` (`Contents/MacOS/cua`, `Contents/Info.plist`, `Contents/Resources/AppIcon.icns`).
  - CLI symlink: tạo ở `~/.local/bin/cua`; đồng thời nếu `/opt/homebrew/bin` (Apple Silicon) hoặc `/usr/local/bin` (Intel) tồn tại và user hiện tại ghi được thì tạo thêm symlink ở đó để gõ `cua` chạy ngay không cần sửa `.zshrc`. Nếu không ghi được thư mục hệ thống nào trong `PATH`, in hướng dẫn 1 dòng thêm `~/.local/bin` vào `PATH`.
  - Cấu hình & dữ liệu: `~/Library/Application Support/cua/` (`config.toml`, `apps.toml`, `learn.tsv`, `cua.lock`).
  - Khởi động cùng máy: `~/Library/LaunchAgents/com.truongletann.cuakey.plist` (`RunAtLoad = true`, `ProcessType = Interactive`, `KeepAlive = { SuccessfulExit = false }` — thoát bằng "Thoát cua" sẽ dừng hẳn, còn crash sẽ tự chạy lại).
- **Chế độ chờ khi thiếu quyền Accessibility (đề xuất kỹ thuật):** Khi khởi động mà `AXIsProcessTrusted()` là `false`, `cua` **không thoát lỗi** (tránh vòng lặp `launchd` respawn + bung popup), mà vẫn hiện trên Menu Bar ở trạng thái chờ (icon xám/dấu `!` + mục menu **"Cấp quyền Accessibility…"**), tự mở prompt hệ thống 1 lần lúc mới bật, rồi dùng `CFRunLoopTimer` kiểm tra `AXIsProcessTrusted()` mỗi 1.5 giây để **tự động gắn `CGEventTap` ngay khi người dùng gạt bật quyền** (không cần khởi động lại app). Với `cua --debug`, in thông báo đang chờ cấp quyền ra terminal rồi tự chạy tiếp ngay khi có quyền.
- **Phạm vi `Esc` sau Space (`VerifiedRange`) qua AX (khớp `cua-level2-spec-v1.md` §2.2):** Chỉ bật trên allowlist app AppKit native đã xác minh (`com.apple.textedit`, `com.apple.notes`, `com.apple.mail`), đặt `AXUIElementSetMessagingTimeout` = 50 ms, đọc đúng đoạn văn bản bằng `kAXStringForRangeParameterizedAttribute` (không đọc toàn bộ tài liệu qua `kAXValueAttribute`), kiểm tra `AXUIElementIsAttributeSettable` cho cả range và selected text trước khi sửa, và tuyệt đối không fallback `CGEventPost`.
- **Phát hiện ô mật khẩu (khớp `cua-level2-spec-v1.md` §2.2):** Dùng `IsSecureEventInputEnabled()` trên mỗi phím thường (O(1), 0 IPC, phủ ô mật khẩu native macOS/Safari/Keychain) kết hợp kiểm tra `AXSecureTextField` khi đổi app và trước mọi thao tác đọc/sửa AX; không chạy `AXObserver` phức tạp trong trình duyệt.
- **Theo dõi ứng dụng foreground 0-IPC:** Dùng thuần `NSWorkspace` (`frontmostApplication` + `NSWorkspaceDidActivateApplicationNotification`), không đưa 3 app overlay (Spotlight/Raycast/Alfred) vào `AUTOCOMPLETE_APPS` để tránh code chết và tránh IPC trong callback phím.
- **Icon Menu Bar & thao tác chuột:**
  - Icon 18×18 pt Retina (`@2x` 36×36 px) vẽ bằng CoreGraphics/AppKit từ màu & dáng chữ `V` (`#FF6A3D`) / `E` (xám) tương đồng `assets/tray-v.svg` và `assets/tray-e.svg` (cùng trạng thái chờ khi thiếu quyền Accessibility).
  - Click trái: chuyển nhanh Anh↔Việt (hoặc mở hướng dẫn cấp quyền nếu đang chờ Accessibility); click phải (hoặc `Ctrl+Click`): mở menu (giống 1:1 Windows).
- **Icon `.app`:** Đóng gói `assets/logo.png` (256×256 RGBA, 27 KB) vào container `.icns` (`ic08`) thuần Rust (~15 dòng code, không thêm crate xử lý ảnh).

---

### 4.3 Cấu trúc module trong `crates/app`

```text
crates/app/src/
├── main.rs        # Dispatch cfg(windows) / cfg(target_os = "macos"), help text theo OS
├── common.rs      # (Mới) Logic dùng chung không phụ thuộc OS: today_ymd, load/save config/apps/learn, current_version
├── apps.rs        # Giữ nguyên Windows .exe + thêm danh sách Bundle ID macOS (ENGLISH_BY_DEFAULT, AUTOCOMPLETE_APPS)
├── keys.rs        # Giữ nguyên Win32 vk + thêm submodule `mac` (kVK keycodes, classify, Cmd+Shift ToggleDetector)
├── install.rs     # Giữ nguyên Windows Task XML + thêm sinh LaunchAgent plist, Info.plist, ICNS container
├── update.rs      # Giữ nguyên ed25519 verify + thêm hằng số tên asset theo OS (cua.exe / cua-macos-universal)
├── win/           # Giữ nguyên, chỉ trỏ các helper chung sang common.rs nếu gọn (không đổi hành vi)
└── macos/         # (Mới) Tầng adapter macOS
    ├── mod.rs         # Single-instance lock, NSApplication + lazy CGEventTap + timer chờ quyền, State, termination flush
    ├── ffi.rs         # Khai báo extern "C" tối giản cho CoreGraphics/CoreFoundation/AX/Carbon/libobjc
    ├── inject.rs      # CGEventPost: autocomplete breaker, Backspace, Unicode 1 ký tự/lần, cờ MAGIC, flags=0
    ├── ax.rs          # AXIsProcessTrustedWithOptions, phát hiện AXSecureTextField, VerifiedRange (Esc sau Space)
    ├── foreground.rs  # NSWorkspace frontmostApplication Bundle ID + lắng nghe NSWorkspaceDidActivateApplicationNotification
    ├── tray.rs        # NSStatusBar icon V/E/chờ-quyền + NSMenu + thông báo osascript
    ├── http.rs        # HTTPS GET qua /usr/bin/curl (Location header & tải binary, giới hạn 8 MB)
    └── setup.rs       # install (gói CuaKey.app + codesign ad-hoc + LaunchAgent + symlink), uninstall, update
```

---

### 4.4 Chi tiết hành vi từng thành phần macOS

#### A. Bắt phím, chuột & phát hiện `Cmd+Shift` (`keys::mac` + `macos/mod.rs`)
1. **Khởi tạo & chờ quyền Accessibility:**
   - Khởi tạo `NSApplication` (`NSApplicationActivationPolicyAccessory`) và `NSStatusBar` trước, tách biệt khỏi việc gắn `CGEventTap`.
   - Nếu `ax::is_trusted(false)` là `true`: tạo và gắn `CGEventTap` ngay.
   - Nếu `false`: gọi `ax::is_trusted(true)` 1 lần (mở hộp thoại cấp quyền hệ thống), hiển thị trạng thái chờ quyền trên Menu Bar (và in ra terminal nếu `--debug`), khởi động `CFRunLoopTimer` chu kỳ 1.5s gọi `ax::is_trusted(false)` — ngay khi được cấp quyền thì hủy timer, tạo & gắn `CGEventTap`, và chuyển icon sang `V`/`E` theo app hiện tại.
2. **Tạo tap:** `CGEventTapCreate(kCGHIDEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault, mask, callback, user_info)` với fallback `kCGSessionEventTap` nếu `kCGHIDEventTap` trả về null.
   - `mask` gồm: `KeyDown`, `KeyUp`, `FlagsChanged`, `LeftMouseDown`, `RightMouseDown`, `OtherMouseDown`.
   - Gắn `CFRunLoopSource` vào `CFRunLoopGetMain()` (chạy chung vòng lặp sự kiện với `NSApplication` để không phát sinh đồng bộ hóa đa luồng phức tạp trong state gõ).
3. **Tự phục hồi tap:** Khi nhận `kCGEventTapDisabledByTimeout` hoặc `kCGEventTapDisabledByUserInput`, gọi ngay `CGEventTapEnable(tap, true)` và `state.invalidate()`.
4. **Chống lặp & tách sự kiện ngoài:**
   - Mọi sự kiện do `cua` tạo ra gắn `kCGEventSourceUserData = 0x6375_6100` (`MAGIC`) → callback gặp `MAGIC` trả nguyên event ngay lập tức.
   - Trong chế độ thường (`!test_mode()`): sự kiện `KeyDown` có `kCGEventSourceUnixProcessID != 0` (sinh ra từ app/tool khác) → `state.invalidate()` và trả nguyên event.
   - Trong bản debug có `CUA_TEST_INJECTED=1`: cho phép xử lý sự kiện giả lập (tương đương Windows) và dùng lock file riêng `cua-test.lock`.
5. **An toàn ô mật khẩu:**
   - Kiểm tra `IsSecureEventInputEnabled() != 0` (nhanh, O(1), không IPC) trước mỗi phím; khi bật → `state.invalidate()` và pass-through.
   - Ngoài ra khi đổi app và bắt buộc trước thao tác `AX` (`Esc` sau Space), kiểm tra `ax::is_secure_focused()` (`AXSecureTextField`) → từ chối đọc/sửa.
6. **Phát hiện `Cmd+Shift` (`keys::mac::ToggleDetector`):**
   - Trên macOS, phím bổ trợ phát sinh sự kiện `kCGEventFlagsChanged` chứa bitmask `CGEventFlags`.
   - Logic thuần trong `keys::mac::ToggleDetector`:
     - Nhận `on_flags(cmd, shift, other_mod)` (trong đó `other_mod = ctrl || option`):
       - Nếu `cmd && shift && !other_mod`: đặt `armed = true`.
       - Nếu `other_mod` đang giữ: đặt `armed = false`.
       - Nếu `armed` đang bật và `cmd` hoặc `shift` vừa nhả: trả `true` và đặt `armed = false`.
     - Nhận `on_key_down()` (bất kỳ phím thường nào nhấn xuống) hoặc `cancel()` (click chuột) → đặt `armed = false`.
   - Đảm bảo `Cmd+Shift` bấm-nhả đổi V↔E; `Cmd+Shift+P`, `Cmd+Shift+4`, `Cmd+Shift+Opt+V`, `Cmd+Shift+Click` đều không kích hoạt.
7. **Phân loại phím & ký tự ranh giới (`keys::mac::classify`):**
   - Nếu `cmd || ctrl || option` đang giữ → `Kind::Reset`.
   - Bảng mã Carbon `kVK_*`:
     - `0x33` (Delete/Backspace) → `Kind::Backspace`
     - `0x35` (Escape) → `Kind::Escape`
     - `0x31` (Space) → `Kind::Boundary` (`' '`, `BoundaryKind::PhysicalSpace`)
     - `0x24` (Return), `0x4C` (Keypad Enter) → `Kind::Boundary` (`'\n'`, `BoundaryKind::OtherWhitespace`)
     - `0x30` (Tab) → `Kind::Boundary` (`'\t'`, `BoundaryKind::OtherWhitespace`)
     - Mũi tên (`0x7B..=0x7E`), ForwardDelete (`0x75`), Home/End/PgUp/PgDn (`0x73, 0x77, 0x74, 0x79`), F1–F20 (`0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A`) → `Kind::Reset`.
     - Phím in được khác: đọc ký tự từ `CGEventKeyboardGetUnicodeString` (dùng đúng layout bàn phím hiện hành, không đổi trạng thái dead key):
       - Chữ cái ASCII `a..=z` / `A..=Z` → `Kind::Letter(c)` (đã phản ánh Shift/CapsLock; đồng thời gọi `engine.set_caps_lock(mods.caps)` như Windows).
       - Số / dấu câu / ký tự không phải chữ cái → `Kind::Boundary` với `BoundaryKind::Punctuation` hoặc `OtherWhitespace` (hoặc `Unknown` nếu không đọc được).
8. **Không chặn callback bằng I/O:**
   - Khi `apps.toml` hoặc `learn.tsv` cần ghi, đẩy nhiệm vụ ghi sang một luồng worker nhẹ (qua `std::sync::mpsc::Sender` + ghi nguyên tử `*.tmp` rồi `rename`), giữ thời gian trong callback ở mức microsecond.
   - Khi thoát (`SIGTERM`, `SIGINT`, `NSApplicationWillTerminateNotification`, menu "Thoát cua"), xả nốt `learn.tsv` nếu dirty trước khi thoát.

#### B. Bơm ký tự & chống nuốt chữ (`macos/inject.rs`)
- Dùng nguồn sự kiện riêng `CGEventSourceCreate(kCGEventSourceStatePrivate)` và đặt **`CGEventSetFlags(ev, 0)`** cho mọi Backspace/Unicode được bơm ra (tránh bị dính `Shift` khi đang gõ hoa như `VIEEJT`, hoặc dính `CapsLock`).
- Mọi sự kiện gắn `kCGEventSourceUserData = MAGIC`.
- **Thứ tự thực hiện `Action`:**
  1. Nếu `action.delete > 0`:
     - Nếu app thuộc `AUTOCOMPLETE_APPS` (Chrome, Safari, Edge, Brave, Arc, Firefox, Opera, Vivaldi, Zen, Excel): gửi 1 ký tự giả `'~'` (down+up) để thay đoạn gợi ý đang bôi đen, rồi gửi `action.delete + 1` phím Backspace (`kVK_Delete = 0x33`, down+up).
     - App khác: gửi `action.delete` phím Backspace (down+up).
  2. Nếu vừa xóa vừa chèn (`delete > 0 && !insert.is_empty()`): nghỉ `DELETE_SETTLE` (2 ms, tương đương Windows) để app kịp xử lý Backspace trước khi nhận ký tự Unicode mới.
  3. Với từng ký tự (`char`) trong `action.insert`: mã hóa UTF-16 (1 hoặc 2 `u16`), tạo sự kiện phím keycode `0`, gọi `CGEventKeyboardSetUnicodeString`, gửi down rồi up. (Gửi từng ký tự đơn lẻ giúp tương thích ổn định với JetBrains, Terminal, Electron và AppKit.)
  4. Nếu `action.pass` (cần cho phím gốc đi tiếp sau khi sửa chữ, vd. phím Space sau khi khôi phục từ tiếng Anh): bơm lại phím gốc (down + up) với đúng keycode & flags ban đầu (kèm `MAGIC`) ở cuối lô để đảm bảo thứ tự tuyệt đối.
- Sau khi gửi xong trong callback: trả về `NULL` (nuốt sự kiện gốc đã được thay thế). Nếu tạo event thất bại → `state.invalidate()`.

#### C. Accessibility & `Esc` sau Space (`macos/ax.rs`)
- `is_trusted(prompt: bool) -> bool`: gọi `AXIsProcessTrustedWithOptions` với `kAXTrustedCheckOptionPrompt`.
- `is_secure_focused() -> bool`: truy vấn `AXUIElementCreateSystemWide()` (timeout 50 ms) → `kAXFocusedUIElementAttribute` → kiểm tra `kAXSubroleAttribute == "AXSecureTextField"`.
- `VERIFIED_RANGE_APPS`: allowlist app AppKit native đã kiểm chứng an toàn với AX (`com.apple.textedit`, `com.apple.notes`, `com.apple.mail`).
- `replace_verified(expected: &str, replacement: &str) -> RewriteResult`:
  - Dùng riêng cho nhánh **`Esc` ngay sau Space** (khi app nằm trong `VERIFIED_RANGE_APPS`, `engine.current().is_empty()`, và `post_space_meta` khớp `(frontmost_pid, generation)`).
  - Đặt `AXUIElementSetMessagingTimeout(elem, 0.05)` (50 ms) để không bao giờ gây timeout `CGEventTap`.
  - Kiểm tra không phải `AXSecureTextField` và xác minh `AXUIElementIsAttributeSettable` trả `true` cho cả `kAXSelectedTextRangeAttribute` lẫn `kAXSelectedTextAttribute` trước khi sửa.
  - Đọc `kAXSelectedTextRangeAttribute` (`CFRange { location, length }`): yêu cầu `length == 0` và `location >= expected_utf16.len()`.
  - Đọc đúng lát cắt `[location - expected_utf16.len(), expected_utf16.len()]` bằng `kAXStringForRangeParameterizedAttribute` (tránh copy toàn bộ văn bản dài) và so khớp chính xác UTF-16 với `expected`.
  - Nếu khớp: đặt `kAXSelectedTextRangeAttribute` về lát cắt đó, sau đó đặt `kAXSelectedTextAttribute` bằng `replacement`.
  - Thất bại trước khi đổi selection → `Rejected` (không đụng văn bản, phím `Esc` đi thẳng tới app). Đổi selection rồi nhưng ghi `kAXSelectedTextAttribute` lỗi → khôi phục caret về `location` và trả `Unknown` (nuốt `Esc`, `invalidate()`, không học).

#### D. Nhận diện app đang focus & bảng mặc định (`macos/foreground.rs` + `apps.rs`)
- Lấy app foreground qua `NSWorkspace.sharedWorkspace.frontmostApplication` → `(pid, bundle_id_lowercase)` (fallback về `localizedName` nếu app CLI không có Bundle ID). Hoàn toàn 0-IPC.
- Đăng ký observer `NSWorkspaceDidActivateApplicationNotification` trên `NSWorkspace.sharedWorkspace.notificationCenter` để cập nhật chế độ & icon Menu Bar ngay khi chuyển cửa sổ (`Cmd+Tab`, click cửa sổ khác), đồng thời đối chiếu nhanh khi nhận phím đầu tiên.
- Danh sách Bundle ID macOS bổ sung vào [`crates/app/src/apps.rs`](../../../crates/app/src/apps.rs):
  - **Mặc định `E`:** VS Code (`com.microsoft.vscode`, `com.microsoft.vscodeinsiders`), Cursor (`com.todesktop.230313mzl4w4u92`), Windsurf (`com.exafunction.windsurf`), Zed (`dev.zed.zed`), Sublime (`com.sublimetext.3`, `com.sublimetext.4`), Xcode (`com.apple.dt.xcode`), JetBrains IDEs (`com.jetbrains.intellij`, `com.jetbrains.intellij.ce`, `com.jetbrains.pycharm`, `com.jetbrains.pycharm.ce`, `com.jetbrains.goland`, `com.jetbrains.webstorm`, `com.jetbrains.clion`, `com.jetbrains.rider`, `com.jetbrains.rustrover`, `com.jetbrains.datagrip`, `com.jetbrains.phpstorm`), Terminals (`com.apple.terminal`, `com.googlecode.iterm2`, `dev.warp.warp-stable`, `com.mitchellh.ghostty`, `org.alacritty`, `com.github.wez.wezterm`, `net.kovidgoyal.kitty`, `co.zeit.hyper`).
  - **Autocomplete breaker:** Chrome (`com.google.chrome`, `com.google.chrome.canary`), Safari (`com.apple.safari`), Edge (`com.microsoft.edgemac`), Brave (`com.brave.browser`), Firefox (`org.mozilla.firefox`), Opera (`com.operasoftware.opera`), Vivaldi (`com.vivaldi.vivaldi`), Arc (`company.thebrowser.browser`), Zen (`app.zen-browser.zen`), Excel (`com.microsoft.excel`).

#### E. Cài đặt, gỡ bỏ, cập nhật & phân phối (`macos/setup.rs`, `scripts/install.sh`, CI)
- **`cua install`:**
  1. Dừng bản cũ (`launchctl bootout gui/<uid> <plist>` + dừng tiến trình đang giữ `cua.lock` trừ self & `--parent`).
  2. Dựng `~/Applications/CuaKey.app/Contents/{MacOS,Resources}`, chép binary hiện tại vào `Contents/MacOS/cua` (`chmod 0755`), ghi `Info.plist`, ghi `AppIcon.icns`.
  3. Ký ad-hoc ổn định: `codesign --force --sign - --identifier com.truongletann.cuakey ~/Applications/CuaKey.app` (bỏ qua nếu `codesign` không có, nhưng macOS tiêu chuẩn luôn có).
  4. Tạo symlink `~/.local/bin/cua` → `~/Applications/CuaKey.app/Contents/MacOS/cua` (và thêm `/opt/homebrew/bin/cua` hoặc `/usr/local/bin/cua` nếu thư mục đó tồn tại và ghi được).
  5. Ghi `~/Library/LaunchAgents/com.truongletann.cuakey.plist` và khởi chạy qua `launchctl bootstrap gui/<uid> <plist>`.
  6. Nếu chưa có quyền Accessibility, gọi `ax::is_trusted(true)` để mở hộp thoại hệ thống và in hướng dẫn tiếng Việt.
- **`cua uninstall [--all]`:**
  1. `launchctl bootout`, xóa file plist, dừng bản đang chạy.
  2. Nếu `--all`: xóa `~/Library/Application Support/cua/`, xóa các symlink `cua` trỏ về `CuaKey.app`, xóa `~/Applications/CuaKey.app`.
- **`cua update [--check]` & kiểm tra bản mới định kỳ (chỉ thông báo):**
  - Dùng [`macos/http.rs`] (`/usr/bin/curl`) kiểm tra redirect `https://github.com/truongletann/cuakey/releases/latest` → lấy tag → tải `cua-macos-universal` và `cua-macos-universal.sig` → gọi `update::verify(&exe, &sig)` bằng đúng khóa công khai `ed25519`.
  - Khi người dùng chủ động chạy `cua update` hoặc bấm mục cập nhật từ Menu Bar: chép binary đã xác thực ra thư mục tạm (`chmod 0755`), chạy `<tmp>/cua install --parent <pid>` (giữ nguyên cấu hình, `apps.toml`, `learn.tsv`) và nhắc rõ nếu macOS yêu cầu gạt lại quyền Accessibility.
  - Luồng nền trên bản đã cài (`is_installed_copy()`): kiểm tra tag mới nhất 3 phút sau khi khởi động và mỗi 24 giờ (**không tự tải/cài ngầm**). Khi thấy bản mới, gửi thông báo macOS (`osascript display notification`) và cập nhật mục menu trên Menu Bar thành **"Cập nhật lên vX.Y.Z…"** để người dùng chủ động bấm lúc tiện.
- **`scripts/install.sh`:**
  - Script POSIX `sh` tải `cua-macos-universal` từ `releases/latest/download/cua-macos-universal`, gỡ `com.apple.quarantine` (nếu có), `chmod +x`, chạy `install`, dọn file tạm, in hướng dẫn ngắn bằng tiếng Việt.
- **GitHub Actions (`.github/workflows/ci.yml`):**
  - Chạy trên push/PR:
    - `linux`: `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings`.
    - `windows`: `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings`.
    - `macos` (`macos-14`): thêm target `x86_64-apple-darwin`, chạy `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, build `--release -p cua` cho cả `aarch64-apple-darwin` và `x86_64-apple-darwin`, ghép `lipo -create` thành `cua-macos-universal`, kiểm tra dung lượng < 2 MB, upload artifact.

---

## 5. Phạm vi để lại cho bước lập kế hoạch & triển khai

- Tên chính xác các hàm/struct nội bộ trong `macos/ffi.rs` và cách tổ chức helper gửi ObjC message (`msg_send_0`, `msg_send_1`, …) đảm bảo an toàn ABI trên cả `aarch64` và `x86_64`.
- Chi tiết vẽ bitmap/CoreGraphics cho icon `V`/`E` trên Menu Bar.
- Danh sách chính xác cờ `curl` và xử lý parse HTTP status/header chịu lỗi (HTTP/1.1, HTTP/2, chữ hoa/thường header `location:`).
- Tinh chỉnh cập nhật tài liệu `README.md` và `CLAUDE.md` cho quy trình phát hành kèm `cua-macos-universal` + `.sig`.

---

## 6. Kế hoạch kiểm chứng

1. **Unit test chạy tự động trên Linux, Windows và macOS (`cargo test --workspace`):**
   - `keys::mac`: phân loại phím chữ/hoa/thường, CapsLock, Backspace, Escape, Space/Return/Tab, dấu câu, phím điều hướng/F-key, tổ hợp Cmd/Ctrl/Option; `ToggleDetector` (`Cmd+Shift` bấm-nhả, `Cmd+Shift+P`, `Cmd+Shift+Click`, `Cmd+Shift+Option`, chỉ giữ `Cmd`/`Shift`).
   - `apps`: danh sách Bundle ID mặc định `E` và danh sách `AUTOCOMPLETE_APPS` trên macOS.
   - `install`: sinh `LaunchAgent` plist, `Info.plist`, escape XML ký tự đặc biệt trong đường dẫn home, kiểm tra header & kích thước container `icns_from_png`.
   - `update`: chọn tên asset theo OS + kiểm tra chữ ký `ed25519`.
2. **CI trên macOS thật (`macos-14`):** biên dịch thành công cả `aarch64-apple-darwin` và `x86_64-apple-darwin`, pass `cargo test --workspace` & `cargo clippy --workspace --all-targets -- -D warnings`, ghép `lipo` thành `cua-macos-universal` và xác minh kích thước < 2 MB.
3. **Checklist kiểm thử tay trên máy Mac thật:**
   - Chạy `scripts/install.sh` / `cua install` → kiểm tra `~/Applications/CuaKey.app`, quyền Accessibility, Menu Bar icon `V`/`E`, `LaunchAgent` sau đăng nhập lại.
   - Gõ tiếng Việt & song ngữ trên TextEdit, Notes, Chrome, Safari, VS Code, Terminal; kiểm tra `VIEEJT`, `nguowif`, `test`, `thí ↔ this` bằng `Esc` (trong từ và sau Space ở TextEdit/Notes), thanh địa chỉ Chrome/Safari không nuốt chữ.
   - Đổi V↔E bằng `Cmd+Shift`, xác minh `Cmd+Shift+P` trong VS Code không đổi chế độ, chuyển app tự đổi icon `V`/`E` và nhớ qua khởi động lại.
   - Kiểm tra ô mật khẩu native macOS (System Settings / Safari password / Keychain — `IsSecureEventInputEnabled`) không bị bỏ dấu.
   - Kiểm tra `cua --debug`, `cua learn`, `cua update --check`, `cua uninstall --all`.
