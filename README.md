<p align="center">
  <img src="assets/logo.png" width="112" alt="CuaKey logo">
</p>

<h1 align="center">CuaKey (<code>cua</code>)</h1>

<p align="center">
  <b>Bộ gõ Telex song ngữ Việt–Anh siêu nhẹ cho lập trình viên — viết bằng Rust, 1 file <code>cua.exe</code> (~510 KB) trên Windows &amp; Universal Binary <code>cua-macos-universal</code> (&lt; 2 MB) trên macOS, chạy 100% offline.</b>
</p>

<p align="center">
  <a href="https://github.com/truongletann/cuakey/releases/latest"><img src="https://img.shields.io/github/v/release/truongletann/cuakey?style=for-the-badge&color=FF6A3D&label=phi%C3%AAn%20b%E1%BA%A3n" alt="Release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 10/11">
  <img src="https://img.shields.io/badge/macOS-13%2B%20(Apple%20Silicon%20%7C%20Intel)-000000?style=for-the-badge&logo=apple&logoColor=white" alt="macOS 13+">
  <img src="https://img.shields.io/badge/Rust-100%25-B7410E?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-1FA99A?style=for-the-badge" alt="MIT"></a>
</p>

---

## Vì sao có CuaKey?

Bộ gõ tiếng Việt truyền thống hay "phá" lúc viết code hoặc chat kỹ thuật: biến `camelCase` bị bỏ dấu, `cast as int` thành `cát á int`, `hàm cos` thành `hàm có`, `user` nhấp nháy chữ `ú`, thanh địa chỉ Chrome nuốt chữ, Notepad Windows 11 lặp ký tự. **CuaKey** sinh ra để **gõ tiếng Việt pha tiếng Anh tự nhiên ngay trong chế độ V và tránh đường tuyệt đối khi đang code**.

- 🪶 **Siêu nhẹ & offline 100%** — 1 file `cua.exe` khoảng **510 KB** (Windows) hoặc Universal Binary `cua-macos-universal` dưới **2 MB** cho cả Apple Silicon & Intel (macOS), không dependency nặng, không chạy dịch vụ nền thừa, core xử lý phím dưới **10 µs (p99)**.
- ⌨️ **Telex gõ thẳng, gọn tay** — chữ hiện trực tiếp không gạch chân preedit; dấu phụ (`aa/ee/oo`, `dd`, `aw/ow/uw/uow`) chỉ áp khi gõ liền để giảm tối đa xung đột với tiếng Anh.
- 🧠 **Song ngữ Việt–Anh theo ngữ cảnh (Level 2)** — tự phân biệt các từ giao nhau nhờ cửa sổ 2 từ trái (`prev2`, `prev1`), viết hoa giữa câu / ALL CAPS, và bảng từ điển tĩnh nhị phân ~16 KB:
  - `cái bug á` vs `cast as int` · `hàm cos` vs `tôi có` / `source code có`
  - `mua 1 lít xăng` vs `tạo 1 list mới` · `bánh tét` vs `chạy test` · `bé ú` vs `ở US`
  - Giảm nhấp nháy ngay trong lúc gõ (`create user`, `await async`, `is`).
- 📚 **Tự học cục bộ (`learn.tsv`)** — lật từ bằng **`Esc` hai chiều** (`thí ↔ this`, `rust ↔ rút`, `test ↔ tét`) để dạy bộ gõ nhớ ngữ cảnh, kèm `ToneProfile` tự học thứ tự gõ dấu thanh cá nhân. Lưu hoàn toàn cục bộ ở `%APPDATA%\cua\learn.tsv` (Windows) hoặc `~/Library/Application Support/cua/learn.tsv` (macOS), không lưu lịch sử câu.
- 🗂️ **Nhớ chế độ theo từng app** — mặc định **E** trong IDE/Terminal, **V** ở trình duyệt/chat; bạn đổi ở app nào, CuaKey nhớ cho app đó qua cả lần khởi động lại.
- 🛡️ **Chống nuốt/lặp chữ** — xử lý riêng thanh địa chỉ Chrome/Edge/Safari/Arc và kênh `EM_REPLACESEL` cho Notepad Windows 11 (kèm chặn đọc ô mật khẩu `ES_PASSWORD` trên Windows, `AXSecureTextField` / Secure Input trên macOS, và hỗ trợ `Esc` sau Space trên vùng xác minh được).
- 🔒 **Gõ được trong app chạy Admin** (Terminal Admin, Task Manager trên Windows) khi cài bằng `cua install`; trên macOS cài gọn vào `~/Applications/CuaKey.app` kèm LaunchAgent (không cần quyền root).
- 🧰 **CLI-first** — `install`, `uninstall --all`, `update`, `learn`, `--debug`.

---

## 🚀 Cài đặt

### macOS (Apple Silicon & Intel)

Mở **Terminal** và dán:

```sh
curl -fsSL https://raw.githubusercontent.com/truongletann/cuakey/main/scripts/install.sh | sh
```

Script tải Universal Binary `cua-macos-universal`, gỡ thuộc tính quarantine rồi chạy `cua install`: cài `~/Applications/CuaKey.app` (ký ad-hoc), tạo symlink CLI `cua` (`~/.local/bin/cua` và `/opt/homebrew/bin/cua` hoặc `/usr/local/bin/cua` nếu ghi được), và đăng ký LaunchAgent tự chạy mỗi lần đăng nhập macOS.

> [!IMPORTANT]
> **Quyền Accessibility (macOS):** Lần đầu chạy, mở **System Settings → Privacy & Security → Accessibility** và bật công tắc cho **CuaKey** để CuaKey bắt và sửa phím. Khi chưa có quyền, biểu tượng trên Menu Bar hiển thị dấu **`!`** (click trái để mở thẳng cài đặt Accessibility, hoặc click phải / `Ctrl`+click → **Cấp quyền Accessibility…**).

### Windows 10 / 11

#### Cách 1 — một dòng lệnh (khuyên dùng)

Mở **PowerShell** và dán:

```powershell
irm https://raw.githubusercontent.com/truongletann/cuakey/main/scripts/install.ps1 | iex
```

Script tải `cua.exe` bản mới nhất rồi chạy `cua install`. Windows hỏi quyền Admin **một lần** (để gõ được cả trong app chạy Admin) — bấm **Yes**. Xong là icon **V** hiện ở khay hệ thống và CuaKey tự chạy mỗi lần đăng nhập.

#### Cách 2 — tải về và nhấp đúp

1. Tải [`cua.exe`](https://github.com/truongletann/cuakey/releases/latest/download/cua.exe) từ trang [Releases](https://github.com/truongletann/cuakey/releases/latest).
2. **Nhấp đúp** `cua.exe` → hộp thoại hỏi *Cài cua vào máy?* → chọn **Yes**, rồi bấm **Yes** ở hộp quyền Admin của Windows.

Chọn **No** nếu chỉ muốn chạy thử lần này (không cài gì).

> [!NOTE]
> `cua.exe` chưa được ký chứng chỉ thương mại nên lần đầu Windows SmartScreen có thể cảnh báo. Chọn **More info → Run anyway**. Mã nguồn công khai ở repo này, bạn có thể tự build (xem [Phát triển](#-phát-triển)).

### Cập nhật lên bản mới

- **Windows (tự động):** bản đã cài tự kiểm tra bản mới 3 phút sau khi khởi động và mỗi 24 giờ. Có bản mới thì tự tải, **xác thực chữ ký `ed25519`** (khớp khóa công khai nhúng sẵn — file bị sửa hay giả mạo sẽ bị từ chối) rồi tự cài ngầm, không hiện UAC.
- **macOS (kiểm tra nền chỉ thông báo):** bản đã cài tự kiểm tra bản mới 3 phút sau khi khởi động và mỗi 24 giờ rồi **chỉ hiện thông báo** (không tự tải hay tự cài ngầm để tránh làm gián đoạn quyền Accessibility). Khi có bản mới, bấm biểu tượng Menu Bar → **Cập nhật lên vX.Y.Z…** hoặc chạy `cua update` — CuaKey sẽ tải, **xác thực chữ ký `ed25519`** rồi cài; nếu macOS nhắc lại quyền Accessibility, chỉ cần tắt rồi bật lại CuaKey trong System Settings.

Gõ tắt, cấu hình theo app và hồ sơ học `learn.tsv` được giữ nguyên trên cả hai hệ điều hành.

Cập nhật ngay bằng dòng lệnh:

```sh
cua update            # tải bản mới nhất, kiểm chữ ký rồi cài
cua update --check    # chỉ xem có bản mới không
```

Hoặc chuột phải icon khay (Windows) / biểu tượng Menu Bar (macOS) → **Kiểm tra cập nhật…**. Xem phiên bản đang chạy: rê chuột lên icon khay, mở menu hoặc chạy `cua --version`.

### Gỡ cài đặt

Chuột phải icon khay / biểu tượng Menu Bar → **Gỡ cài đặt cua…** → xác nhận. Hoặc bằng dòng lệnh:

```sh
cua uninstall          # dừng cua + bỏ tự khởi động (giữ cấu hình)
cua uninstall --all    # gỡ sạch: thêm xóa cấu hình và file cài (cua.exe / ~/Applications/CuaKey.app + symlink)
```

---

## 📖 Hướng dẫn dùng

### Gõ Telex (tối ưu cho dev — không dùng luật gõ muộn)

| Gõ | Ra | | Gõ | Ra (dấu thanh — đặt tự do trong từ) |
|---|---|---|---|---|
| `aa` | â | | `s` | sắc — `as` → á |
| `aw` | ă | | `f` | huyền — `af` → à |
| `ee` | ê | | `r` | hỏi — `ar` → ả |
| `oo` | ô | | `x` | ngã — `ax` → ã |
| `ow` | ơ | | `j` | nặng — `aj` → ạ |
| `uw` | ư | | `z` | xóa dấu — `asz` → a |
| `uow` | ươ / uơ | | | |
| `dd` | đ | | | |

Quy tắc gọn:
- **Dấu phụ gõ liền tay:** `aa/ee/oo`, `dd`, `aw/ow/uw/uow` chỉ áp khi gõ liền ngay sau nguyên âm (`Vieejt` → **Việt**, `nguowif` → **người**, `dduowcj` → **được**, `thuowr` → **thuở**, `huowu` → **hươu**, `Luwu` → **Lưu**). Không dùng `w` đứng riêng thành `ư` nên mọi từ tiếng Anh bắt đầu bằng `w` (`war`, `was`, `world`, `width`, `write`) không bao giờ nhấp nháy dấu.
- **Dấu thanh tự do:** `tieengs`, `tieesng` đều ra **tiếng**; `Vieejt` hay `vieetj` đều ra **Việt**.
- **Gõ đúp hủy dấu:** `ass` → `as`, `aaa` → `aa`, `uww` → `uw`, `uoww` → `uow`, `tesst` → `test`.
- **Chữ hoa giữ nguyên:** `Vieejt` → **Việt**, `VIEEJT` → **VIỆT**.
- **Viết tắt với `đ` & kéo dài chữ:** `ddc` → **đc**, `ddt` → **đt**, `trowifiii` → **trờiiii**.
- Đặt dấu **kiểu cũ**: hòa, thủy, khỏe.

### Gõ song ngữ Việt–Anh trong chế độ V

**Cứ gõ tự nhiên.** CuaKey tự nhận diện phần lớn tiếng Anh, cú pháp code (`camelCase`, `snake_case`, `test.rs,`, `std::io`, URL, email, `` `backtick` ``, `#tag`, `$var`, `--flag`) và chấm điểm ngữ cảnh cho các từ trùng nhau:

- `cái bug á` · `cast as int` · `hàm cos` · `tôi có` · `source code có`
- `mua 1 lít xăng` · `tạo 1 list mới` · `bánh tét` · `chạy test` · `bé ú` · `ở US`
- `dùng Rust để` · `rút tiền` (`ruts tieenf`) · `create user` · `await async`

Khi một từ trùng bị đoán ngược ý:
- Bấm **`Esc` ngay trong từ** để **lật hai chiều** (`thí ↔ this`, `rust ↔ rút`, `test ↔ tét`). Bấm `Esc` lần 2 để quay lại ban đầu và hủy học.
- Trên **Notepad** (Windows) và các app AppKit hỗ trợ `VerifiedRange` trên **macOS** (TextEdit, Notes, Mail — vùng soạn thảo xác minh được UTF-16 & con trỏ), bấm **`Esc` ngay sau 1 phím Space** cũng lật được từ vừa chốt.
- Sau khi bạn lật và tiếp tục gõ từ kế tiếp, CuaKey tự lưu trọng số ngữ cảnh vào `%APPDATA%\cua\learn.tsv` (Windows) hoặc `~/Library/Application Support/cua/learn.tsv` (macOS) để lần sau đoán đúng luôn.

### Phím tắt & icon khay / Menu Bar

| Thao tác | Tác dụng |
|---|---|
| `Ctrl` + `Shift` (Windows) · `Cmd` + `Shift` (macOS) — bấm rồi **nhả** | Chuyển Anh ↔ Việt. Không đụng `Ctrl+Shift+P/F/K…` hay `Cmd+Shift+P/F/K…` của IDE |
| `Esc` | Lật hai chiều từ collision (`thí ↔ this`, `rust ↔ rút`) hoặc khôi phục phím gốc; nuốt phím Esc khi có lật chữ để không đóng nhầm popup/modal |
| Click trái icon khay / Menu Bar | Chuyển Anh ↔ Việt (hoặc mở thẳng cài đặt Accessibility khi biểu tượng macOS hiển thị **`!`**) |
| Click phải (hoặc `Ctrl`+click trên macOS) icon khay / Menu Bar | Menu: phiên bản, bật/tắt tiếng Việt, **Mở thư mục cấu hình…**, **Kiểm tra cập nhật…**, **Gỡ cài đặt cua…**, **Thoát cua** (kèm **Cấp quyền Accessibility…** trên macOS khi chưa cấp quyền) |

Icon <img src="assets/tray-v.svg" width="16"> **V** = tiếng Việt, <img src="assets/tray-e.svg" width="16"> **E** = English (trên macOS hiển thị **`!`** khi chưa cấp quyền Accessibility).

### Theo từng ứng dụng

- Mặc định **E** trong: VS Code, Cursor, Windsurf, Zed, Sublime, Visual Studio, Xcode, IntelliJ/PyCharm/GoLand/WebStorm/CLion/Rider/RustRover, Windows Terminal, cmd, PowerShell, Terminal, iTerm2, Warp, Ghostty, Kitty, Alacritty, WezTerm…
- Mặc định **V** ở mọi app khác (Chrome, Edge, Safari, Arc, Zalo, Slack, Word, Notepad, Notes…).
- Đổi V↔E ở app nào, CuaKey tự lưu vào `%APPDATA%\cua\apps.toml` (Windows) hoặc `~/Library/Application Support/cua/apps.toml` (macOS).

### Gõ tắt, cấu hình & quản lý hồ sơ học

Tạo hoặc mở `%APPDATA%\cua\config.toml` (Windows) hoặc `~/Library/Application Support/cua/config.toml` (macOS) — chuột phải icon khay / Menu Bar → **Mở thư mục cấu hình…**:

```toml
[macros]               # bung ra khi gõ Space / Enter / Tab
"@@" = "me@example.com"
btw  = "by the way"
vn   = "Việt Nam"

[apps]                 # chế độ mặc định theo app: "V" hoặc "E"
"code.exe"              = "V"   # Windows: tên file thực thi
"chrome.exe"            = "E"
"com.microsoft.vscode"  = "V"   # macOS: Bundle ID
"com.apple.safari"      = "E"

[learning]             # tắt đọc/ghi hồ sơ học cá nhân (mặc định "true")
enabled = "true"
```

Quản lý hồ sơ học bằng CLI:

```sh
cua learn              # xem nội dung learn.tsv (%APPDATA%\cua\ hoặc ~/Library/Application Support/cua/)
cua learn --clear      # xóa sạch hồ sơ học cá nhân
cua --debug            # in log phím bắt được, buffer và thao tác sửa chữ
```

---

## 🛠 Phát triển

Cần [Rust](https://rustup.rs) cùng Visual Studio Build Tools C++ (Windows) hoặc Xcode Command Line Tools (macOS).

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Windows release (→ target/dist/release/cua.exe)
cargo build --release -p cua --target-dir target/dist

# macOS Universal Binary (→ target/dist/cua-macos-universal)
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release -p cua --target aarch64-apple-darwin --target-dir target/dist
cargo build --release -p cua --target x86_64-apple-darwin --target-dir target/dist
lipo -create target/dist/aarch64-apple-darwin/release/cua target/dist/x86_64-apple-darwin/release/cua -output target/dist/cua-macos-universal
```

| Thư mục | Nội dung |
|---|---|
| `crates/core` | Engine Telex thuần Rust (0 dependency): `word.rs`, `syllable.rs`, `engine.rs`, `lexicon.rs` (blob tĩnh ~16 KB), `context.rs` (Level 2 scoring & presentation), `learning.rs` (`ToneProfile` + `learn.tsv`), `config.rs`. |
| `crates/app` | Tầng OS — Windows (`src/win/`, `windows-sys`: keyboard/mouse hook, `SendInput`, kênh `EM_REPLACESEL` + `VerifiedRange`, icon khay) và macOS (`src/macos/`, raw FFI: `CGEventTap`, `CGEventPost`, `AXUIElement` `VerifiedRange`, `NSStatusBar`, `~/Applications/CuaKey.app` + LaunchAgent); dùng chung nhớ theo app, `install`/`uninstall`/`update`/`learn`. |
| `crates/release` | `cua-release`: công cụ tạo khóa và ký `ed25519` cho `cua.exe.sig` và `cua-macos-universal.sig` (không nằm trong binary phát hành). |
| `tools/` | Script test E2E WinForms/Notepad và `typing-profiler.html`. |

Tài liệu đặc tả: [SPEC.md](SPEC.md) · [cua-level2-spec-v1.md](cua-level2-spec-v1.md).

## 🙏 Ghi công

CuaKey được viết mới hoàn toàn bằng Rust, không dùng lại code hay DLL của bộ gõ nào. Một số ý tưởng được học hỏi từ các dự án mã nguồn mở:

- [**tctvn/cay**](https://github.com/tctvn/cay) — triết lý bộ gõ tối giản cho coder, mẹo ký tự giả chống autocomplete trên Chrome.
- [**tuyenvm/OpenKey**](https://github.com/tuyenvm/OpenKey) — nhớ chế độ Anh/Việt theo từng ứng dụng.
- [**phatMT97/VKey**](https://github.com/phatMT97/VKey) — cách sửa chữ ổn định trên Notepad Windows 11.
- [**BambooEngine/bamboo-core**](https://github.com/BambooEngine/bamboo-core) & [**ZeroX-DG/vi-rs**](https://github.com/ZeroX-DG/vi-rs) — luật âm vị và đặt dấu tiếng Việt.

## 📄 License

[MIT](LICENSE)
