# macOS Support for CuaKey (`cua`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add full macOS (Apple Silicon & Intel) support to CuaKey in `crates/app/src/macos/` with feature parity to Windows while reusing 100% of `crates/core` and `crates/release`.

**Architecture:** Extract platform-neutral helpers (`common.rs`) and add cross-platform pure logic in `keys.rs`, `apps.rs`, `install.rs`, and `update.rs` (unit-tested on Linux, Windows, and macOS). Implement a zero-extra-dependency macOS adapter in `crates/app/src/macos/` using direct `extern "C"` bindings to Apple system frameworks (`CGEventTap`, `CGEventPost`, `AXUIElement`, `NSWorkspace`, `NSStatusBar`, `Carbon`) and `/usr/bin/curl`, self-bundling `~/Applications/CuaKey.app` during `cua install`, plus `scripts/install.sh` and GitHub Actions CI for `macos-14` Universal Binary builds.

**Tech Stack:** Rust (edition 2024), `cua-core` (0 deps), `lexopt`, `ed25519-compact`, direct `extern "C"` Apple frameworks (`CoreGraphics`, `CoreFoundation`, `ApplicationServices`, `AppKit`, `Carbon`, `libobjc`), `/usr/bin/curl`, `/usr/bin/codesign`, `/bin/launchctl`, GitHub Actions (`macos-14` + `lipo`).

**Spec:** [`docs/superpowers/specs/2026-12-30-macos-support-design.md`](../specs/2026-12-30-macos-support-design.md)

## Global Constraints

- Zero new Cargo dependencies for macOS (`Cargo.toml` adds no macOS crates; binary size target < 1 MB per arch, hard cap < 2 MB for `cua-macos-universal`).
- `crates/core` and Windows behavior in `crates/app/src/win/` must remain intact (no functional regressions).
- `unsafe` is permitted only in `crates/app` OS adapters (`win/` and `macos/`), and every `unsafe` block must carry a `// SAFETY: ...` comment.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` must pass cleanly on Linux, Windows, and macOS.
- Toggle shortcut on macOS is `Cmd+Shift` (press-and-release with no intervening key or mouse click).
- Background update checker on macOS is **check & notify only** (3 min after start, then every 24h) — never silently installs; updates require explicit user action (`cua update` or Menu Bar item) and ed25519 signature verification via embedded `PUBLIC_KEY`.
- Missing Accessibility permission on startup must keep `cua` resident in the Menu Bar in a waiting state polling `AXIsProcessTrusted()` every 1.5s and dynamically attaching `CGEventTap` when granted (never exit non-zero to avoid `launchd` respawn storm).
- `Esc` after Space (`VerifiedRange`) on macOS is gated strictly to `VERIFIED_RANGE_APPS` (`com.apple.textedit`, `com.apple.notes`, `com.apple.mail`) with 50 ms AX timeout, `kAXStringForRangeParameterizedAttribute` slice read, and `AXUIElementIsAttributeSettable` pre-checks — never fallback to `CGEventPost`.
- No code copied or ported from GPL-3.0 repositories (`OpenKey`, `cay`, `VKey`, `ibus-bamboo`).

## Review Focus

1. **`ToggleDetector` modifier chord release order & third-modifier cancellation (`keys::mac`):** Holding `Cmd+Shift+Option`, releasing `Option`, then releasing `Shift` must NOT toggle; releasing `Cmd` before `Shift` or `Shift` before `Cmd` must trigger exactly once (never double-trigger on the second modifier's release). — *Pinned in Task 2.*
2. **Unreadable keyboard layout boundary (`keys::mac::boundary_char_and_kind`):** Non-Space boundary keys with unreadable Unicode (`None`) must return `BoundaryKind::Unknown`, never `BoundaryKind::PhysicalSpace`. — *Pinned in Task 2.*
3. **XML escaping & `KeepAlive` exit semantics (`install.rs`):** Home paths with `&`, `<`, `>`, `"`, `'` must escape cleanly in `launch_agent_plist` and `info_plist`, and `LaunchAgent` must use `KeepAlive -> SuccessfulExit = false` so quitting via "Thoát cua" stays exited. — *Pinned in Task 3.*
4. **HTTP/2 lowercase `location:` & proxy header blocks (`update.rs`):** `parse_curl_headers` must handle HTTP/2 lowercase `location:` headers, CRLF/LF line endings, and multi-block proxy responses (`HTTP/1.1 200 Connection established` followed by `HTTP/2 302`). — *Pinned in Task 3.*
5. **AppleScript string escaping (`common.rs`):** Error messages or notification text containing `"`, `\`, or newlines must be escaped before passing to `osascript` so dialogs/notifications cannot break or inject AppleScript. — *Pinned in Task 1.*

---

### Task 1: Platform-Neutral Shared Helpers (`common.rs`) & Cross-OS Clippy Hygiene

**Files:**
- Create: `crates/app/src/common.rs`
- Modify: `crates/app/src/main.rs`
- Modify: `crates/app/src/win/mod.rs`
- Modify: `crates/app/src/win/setup.rs`
- Modify: `crates/app/src/keys.rs`
- Modify: `crates/app/src/install.rs`
- Modify: `crates/app/src/update.rs`

**Interfaces:**
- Consumes: `cua_core::Config`
- Produces:
  - `common::today_ymd() -> String`
  - `common::ymd_from_unix_secs(secs: u64) -> String`
  - `common::current_version() -> String`
  - `common::test_mode() -> bool`
  - `common::load_config(dir: &Path) -> Result<cua_core::Config, String>`
  - `common::load_saved_apps(dir: &Path) -> HashMap<String, bool>`
  - `common::save_apps(dir: &Path, apps: &HashMap<String, bool>) -> Result<(), String>`
  - `common::save_learning(dir: &Path, text: &str) -> Result<(), String>`
  - `common::learn_cmd(path: &Path, clear: bool) -> Result<(), String>`
  - `common::escape_applescript(s: &str) -> String`

- [ ] **Step 1: Write failing unit tests in `crates/app/src/common.rs` (module wired in `main.rs`)**

Create `crates/app/src/common.rs` with tests covering:
- `ymd_from_unix_secs`: epoch `0` → `"1970-01-01"`, `1_767_139_200` (2025-12-31) → `"2025-12-31"`, leap day `1_709_164_800` (2024-02-29) → `"2024-02-29"`.
- `load_config` / `save_apps` / `load_saved_apps` / `save_learning` round-trips in a temp directory, including missing `config.toml` returning `Config::default()`.
- `escape_applescript`: `"a \"quoted\" \\path\nline2"` → `"a \\\"quoted\\\" \\\\path line2"` (escapes `\` and `"`, flattens `\r`/`\n` to spaces).

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ngay_utc_dung_nam_nhuan() {
        assert_eq!(ymd_from_unix_secs(0), "1970-01-01");
        assert_eq!(ymd_from_unix_secs(1_709_164_800), "2024-02-29");
        assert_eq!(ymd_from_unix_secs(1_767_139_200), "2025-12-31");
    }

    #[test]
    fn luu_va_doc_apps_learn_config() {
        let dir = std::env::temp_dir().join(format!("cua-common-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load_config(&dir).unwrap().macros.is_empty());
        let apps = HashMap::from([("com.apple.terminal".to_string(), false)]);
        save_apps(&dir, &apps).unwrap();
        assert_eq!(load_saved_apps(&dir).get("com.apple.terminal"), Some(&false));
        save_learning(&dir, "v1\tthí\tthis\n").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("learn.tsv")).unwrap(), "v1\tthí\tthis\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn escape_chuoi_applescript() {
        assert_eq!(
            escape_applescript("lỗi \"abc\" \\path\ndòng 2\r"),
            r#"lỗi \"abc\" \\path dòng 2 "#
        );
    }
}
```

- [ ] **Step 2: Run tests to verify failure before implementation**

Run: `cargo test -p cua common::tests`
Expected: FAIL (functions not implemented yet).

- [ ] **Step 3: Implement `crates/app/src/common.rs` and wire shared helpers**

Implement all functions in `common.rs` (`save_learning` writes to `learn.tsv.tmp`, removes destination on Windows if present, and renames atomically).
Update `crates/app/src/win/mod.rs` and `crates/app/src/win/setup.rs` to call `crate::common::{today_ymd, test_mode, current_version}` (keeping Windows behavior 100% identical).
Update `crates/app/src/main.rs` to declare `mod common;` and add `#![cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]` so non-target platforms (like Linux CI) still compile and run all pure-logic unit tests with zero clippy warnings.
Add `#[cfg_attr(not(windows), allow(dead_code))]` on Windows-only items in `keys.rs` (`vk`, `is_modifier`, `classify`, `ToggleDetector`) and `install.rs` (`TASK_NAME`, `task_xml`, `path_with`, `path_without`).

- [ ] **Step 4: Run workspace tests and clippy on Linux**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: All tests PASS and clippy exits 0 with zero warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/app/src/common.rs crates/app/src/main.rs crates/app/src/win/mod.rs crates/app/src/win/setup.rs crates/app/src/keys.rs crates/app/src/install.rs crates/app/src/update.rs
git commit -m "refactor(app): extract shared common helpers and fix cross-OS clippy hygiene"
```

---

### Task 2: macOS Key Classification & `Cmd+Shift` `ToggleDetector` (`keys::mac`)

**Files:**
- Modify: `crates/app/src/keys.rs`

**Interfaces:**
- Consumes: `crate::keys::Kind`, `cua_core::BoundaryKind`
- Produces (in `crates/app/src/keys.rs::mac`, compiled on all targets for unit tests):
  - `pub mod kvk` with Carbon virtual keycodes: `DELETE = 0x33`, `ESCAPE = 0x35`, `SPACE = 0x31`, `RETURN = 0x24`, `KEYPAD_ENTER = 0x4C`, `TAB = 0x30`, `FORWARD_DELETE = 0x75`, `LEFT = 0x7B`, `RIGHT = 0x7C`, `DOWN = 0x7D`, `UP = 0x7E`, `HOME = 0x73`, `END = 0x77`, `PAGE_UP = 0x74`, `PAGE_DOWN = 0x79`, and `F1..F20` list (`is_function_key(code: u16) -> bool`).
  - `pub struct MacMods { pub shift: bool, pub caps: bool, pub cmd: bool, pub ctrl: bool, pub option: bool }` with `pub fn has_command(self) -> bool`.
  - `pub fn classify(keycode: u16, unicode: Option<char>, mods: MacMods) -> Kind`
  - `pub fn boundary_char_and_kind(keycode: u16, unicode: Option<char>) -> (char, BoundaryKind)`
  - `pub struct ToggleDetector` with `Default`, `pub fn on_flags(&mut self, cmd: bool, shift: bool, other_mod: bool) -> bool`, `pub fn on_key_down(&mut self)`, `pub fn cancel(&mut self)`.

- [ ] **Step 1: Write failing unit tests in `crates/app/src/keys.rs` (`mod mac_tests`)**

Add tests covering:
- `mac_classify_chu_hoa_thuong`: `'a'` → `Kind::Letter('a')`, `'Z'` with shift → `Kind::Letter('Z')`, `None` unicode fallback on ANSI keycode `0x00` (`kVK_ANSI_A`) with shift/caps XOR → `Kind::Letter('A')` / `Kind::Letter('a')`.
- `mac_classify_dac_biet_va_reset`: `kvk::DELETE` → `Backspace`, `kvk::ESCAPE` → `Escape`, `kvk::SPACE` / `RETURN` / `KEYPAD_ENTER` / `TAB` / digit `'1'` / comma `','` → `Boundary`; arrows, `FORWARD_DELETE`, `HOME`, `END`, `PAGE_UP`, `PAGE_DOWN`, `F1..F20` → `Reset`; any key with `cmd`, `ctrl`, or `option` held → `Reset`.
- `mac_boundary_char_and_kind_khong_gia_space`: `kvk::SPACE` → `(' ', PhysicalSpace)`, `kvk::RETURN` & `kvk::KEYPAD_ENTER` → `('\n', OtherWhitespace)`, `kvk::TAB` → `('\t', OtherWhitespace)`, `Some('@')` → `('@', Punctuation)`, `Some('\u{00A0}')` → `('\u{00A0}', OtherWhitespace)`, non-space `None` → `(' ', Unknown)` (Review Focus #2).
- `mac_toggle_cmd_shift_nha_phim_nao_truoc_cung_doi_mot_lan`:
  - `Cmd` down → `Cmd+Shift` down → release `Shift` (returns `true`) → release `Cmd` (returns `false`, no double-trigger).
  - `Shift` down → `Cmd+Shift` down → release `Cmd` (returns `true`) → release `Shift` (returns `false`).
- `mac_toggle_huy_khi_xen_phim_chuot_hoac_modifier_thu_ba` (Review Focus #1):
  - `Cmd+Shift` + `on_key_down()` (`Cmd+Shift+P`) → release `Shift` returns `false`.
  - `Cmd+Shift` + `cancel()` (mouse click) → release `Shift` returns `false`.
  - `Cmd+Shift` → `Cmd+Shift+Option` (`other_mod = true`) → release `Option` (`cmd=true, shift=true, other_mod=false` — must stay disarmed until fresh press!) → release `Shift` returns `false`.
  - Lone `Cmd` press/release or lone `Shift` press/release returns `false`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p cua keys::mac_tests`
Expected: FAIL (`mac` module does not exist).

- [ ] **Step 3: Implement `pub mod mac` in `crates/app/src/keys.rs`**

Pay careful attention to `ToggleDetector` for Review Focus #1: track `disarmed_until_release: bool` (set when `other_mod` is pressed while `cmd && shift`, or on `on_key_down()`/`cancel()`, cleared only when `!cmd || !shift`) so releasing `Option` back to `Cmd+Shift` does NOT re-arm the toggle!
For `classify`: check `mods.has_command()` first → `Reset`; check `DELETE`/`ESCAPE`/`SPACE`/`RETURN`/`KEYPAD_ENTER`/`TAB`/navigation/`is_function_key`; for remaining keys check `unicode` (`is_ascii_alphabetic()` → `Letter`, other printable non-control → `Boundary`), falling back to ANSI US letter table if `unicode` is `None`.

- [ ] **Step 4: Run workspace tests and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: All tests PASS, clippy 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/app/src/keys.rs
git commit -m "feat(app): add macOS key classification and Cmd+Shift toggle detector"
```

---

### Task 3: macOS App Bundle IDs, Install Generators & Curl Header Parser (`apps.rs`, `install.rs`, `update.rs`)

**Files:**
- Modify: `crates/app/src/apps.rs`
- Modify: `crates/app/src/install.rs`
- Modify: `crates/app/src/update.rs`

**Interfaces:**
- Produces:
  - `apps::is_verified_range_app(app: &str) -> bool` (returns `true` for `com.apple.textedit`, `com.apple.notes`, `com.apple.mail`, case-insensitive)
  - `apps::ENGLISH_BY_DEFAULT` & `apps::AUTOCOMPLETE_APPS` extended with macOS Bundle IDs from spec §4.4.D (no Spotlight/Raycast/Alfred)
  - `install::LAUNCH_AGENT_LABEL: &str = "com.truongletann.cuakey"`
  - `install::launch_agent_plist(exe: &str) -> String`
  - `install::info_plist(version: &str) -> String`
  - `install::icns_from_png(png: &[u8]) -> Vec<u8>`
  - `update::RELEASE_ASSET: &str` (`"cua.exe"` on Windows, `"cua-macos-universal"` on macOS/other)
  - `update::parse_curl_headers(raw: &str) -> (u32, Option<String>)`

- [ ] **Step 1: Write failing unit tests in `apps.rs`, `install.rs`, and `update.rs`**

In `apps.rs`:
- `macos_bundle_id_mac_dinh_va_breaker`:
  - `AppModes::default().mode_for("com.microsoft.VSCode")` == `false`
  - `AppModes::default().mode_for("com.apple.Terminal")` == `false`
  - `AppModes::default().mode_for("com.googlecode.iterm2")` == `false`
  - `AppModes::default().mode_for("com.apple.dt.Xcode")` == `false`
  - `AppModes::default().mode_for("com.google.Chrome")` == `true`
  - `AppModes::default().mode_for("com.apple.TextEdit")` == `true`
  - `needs_autocomplete_breaker("com.apple.Safari")` == `true`
  - `needs_autocomplete_breaker("company.thebrowser.Browser")` == `true`
  - `needs_autocomplete_breaker("com.apple.spotlight")` == `false`
  - `is_verified_range_app("com.apple.TextEdit")` == `true`
  - `is_verified_range_app("com.apple.Notes")` == `true`
  - `is_verified_range_app("com.apple.mail")` == `true`
  - `is_verified_range_app("com.google.Chrome")` == `false`

In `install.rs` (Review Focus #3):
- `macos_plist_escape_va_keepalive`:
  - `launch_agent_plist("/Users/a&b/<c>\"'d/Applications/CuaKey.app/Contents/MacOS/cua")` contains `&amp;`, `&lt;c&gt;`, `&quot;`, `&apos;`, `<key>Label</key><string>com.truongletann.cuakey</string>`, `<key>RunAtLoad</key><true/>`, `<key>SuccessfulExit</key><false/>`, `<key>ProcessType</key><string>Interactive</string>`.
  - `info_plist("0.2.2")` contains `com.truongletann.cuakey`, `<key>CFBundleExecutable</key><string>cua</string>`, `<key>LSUIElement</key><true/>`, `<key>CFBundleIconFile</key><string>AppIcon</string>`, `0.2.2`.
- `macos_icns_tu_png`:
  - Given `include_bytes!("../../../assets/logo.png")`, `icns_from_png(png)` starts with `b"icns"`, bytes `4..8` equal `(16 + png.len() as u32).to_be_bytes()`, bytes `8..12` equal `b"ic08"`, bytes `12..16` equal `(8 + png.len() as u32).to_be_bytes()`, and bytes `16..` equal `png`.

In `update.rs` (Review Focus #4):
- `doc_header_curl_http2_va_proxy`:
  - HTTP/2 lowercase `location:` header with `\r\n` → returns `(302, Some("https://github.com/truongletann/cuakey/releases/tag/v0.3.0"))`.
  - Multi-block proxy response (`HTTP/1.1 200 Connection established\r\n\r\nHTTP/2 302 \r\nlocation: https://github.com/truongletann/cuakey/releases/tag/v0.3.0\r\n\r\n`) → returns `(302, Some(...))` from the final block.
  - Plain `HTTP/1.1 200 OK\nContent-Length: 10\n\n` → returns `(200, None)`.
  - Malformed/empty input → returns `(0, None)` without panicking.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p cua`
Expected: FAIL (new functions/constants not defined).

- [ ] **Step 3: Implement changes in `apps.rs`, `install.rs`, and `update.rs`**

- Extend `xml_escape` in `install.rs` to also escape `'` as `&apos;` (verify existing Windows `task_xml` test still passes).
- Implement `launch_agent_plist`, `info_plist`, `icns_from_png` in `install.rs`.
- Add macOS Bundle IDs and `is_verified_range_app` in `apps.rs`.
- Add `RELEASE_ASSET` and `parse_curl_headers` in `update.rs` (split by blank lines `\r\n\r\n` or `\n\n`, take the last non-empty header block starting with `HTTP/`, parse status code token `[1]`, and extract case-insensitive `location:` trimmed value).

- [ ] **Step 4: Run workspace tests and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: All tests PASS, clippy 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/app/src/apps.rs crates/app/src/install.rs crates/app/src/update.rs
git commit -m "feat(app): add macOS bundle IDs, plist/icns generators, and curl header parser"
```

---

### Task 4: macOS FFI Layer, Accessibility (`ax.rs`), Foreground (`foreground.rs`), and HTTPS (`http.rs`)

**Files:**
- Create: `crates/app/src/macos/ffi.rs`
- Create: `crates/app/src/macos/ax.rs`
- Create: `crates/app/src/macos/foreground.rs`
- Create: `crates/app/src/macos/http.rs`

**Interfaces:**
- Consumes: `crate::update::parse_curl_headers`
- Produces (all `#[cfg(target_os = "macos")]`):
  - `macos::ffi`: CoreGraphics (`CGEvent*`, `CGEventTap*`, `CGEventSource*`, `CGColorSpace*`, `CGContext*`), CoreFoundation (`CFRunLoop*`, `CFMachPort*`, `CFString*`, `CFDictionary*`, `CFNumber*`, `CFRange`, `CFGuard`), ApplicationServices (`AXIsProcessTrusted`, `AXIsProcessTrustedWithOptions`, `AXUIElement*`, `AXValue*`), Carbon (`IsSecureEventInputEnabled`), `libobjc` (`objc_getClass`, `sel_registerName`, `objc_allocateClassPair`, `class_addMethod`, `objc_registerClassPair`, typed `msg_send_*` helpers casting `objc_msgSend` to exact non-variadic fn pointers for `arm64`+`x86_64` ABI safety, `nsstring`, `nsstring_to_rust`, `AutoreleasePool`), GCD main queue (`_dispatch_main_q` + `dispatch_async_f` from `libSystem` — note `dispatch_get_main_queue` is a C macro, not a linkable symbol!), POSIX libc (`flock`, `getuid`, `kill`, `signal`, `isatty`).
  - `macos::ax`:
    - `pub enum RewriteResult { Applied, Rejected, Unknown }`
    - `pub fn is_trusted(prompt: bool) -> bool`
    - `pub fn is_secure_input() -> bool`
    - `pub fn is_secure_focused() -> bool`
    - `pub fn replace_verified(expected: &str, replacement: &str) -> RewriteResult`
  - `macos::foreground`:
    - `pub struct FrontApp { pub pid: i32, pub id: String }`
    - `pub fn current() -> FrontApp`
    - `pub fn observe_activation(callback: extern "C" fn())`
  - `macos::http`:
    - `pub struct Response { pub status: u32, pub location: Option<String>, pub body: Vec<u8> }`
    - `pub fn get(host: &str, path: &str, follow: bool) -> Result<Response, String>`

- [ ] **Step 1: Implement `crates/app/src/macos/ffi.rs`**

Define clean, minimal `#[link(name = "...", kind = "framework")]` blocks for `CoreGraphics`, `CoreFoundation`, `ApplicationServices`, `AppKit`, `Carbon`, and `#[link(name = "objc")]` for Objective-C runtime (`objc_msgSend`, `objc_getClass`, `sel_registerName`, `objc_allocateClassPair`, `objc_registerClassPair`, `class_addMethod`, `objc_autoreleasePoolPush`, `objc_autoreleasePoolPop`).
Never call `objc_msgSend` as variadic; define small typed inline wrappers (`msg_send_id0`, `msg_send_id1`, `msg_send_id2`, `msg_send_void0`, `msg_send_void1`, `msg_send_bool0`, `msg_send_i32_0`, `msg_send_u64_0`, `msg_send_f64_id1`, `msg_send_size1`, etc.) that `transmute` `objc_msgSend` to the exact `unsafe extern "C" fn(...)` signature.
Include `CFGuard<T>` (calls `CFRelease` on drop) and `// SAFETY: ...` comments on every `unsafe` block.

- [ ] **Step 2: Implement `crates/app/src/macos/ax.rs`**

Implement:
- `is_trusted(prompt: bool) -> bool` using `AXIsProcessTrusted()` when `!prompt`, or `AXIsProcessTrustedWithOptions` with `{ kAXTrustedCheckOptionPrompt: kCFBooleanTrue }` when `prompt`.
- `is_secure_input() -> bool` via `IsSecureEventInputEnabled() != 0`.
- `is_secure_focused() -> bool` querying `AXUIElementCreateSystemWide()` (timeout `0.05`s) → `AXFocusedUIElement` → checking `AXSubrole == "AXSecureTextField"`.
- `replace_verified(expected: &str, replacement: &str) -> RewriteResult`:
  1. Get focused element with 50 ms `AXUIElementSetMessagingTimeout`; reject if null or `AXSecureTextField`.
  2. Pre-check `AXUIElementIsAttributeSettable` is `true` for BOTH `AXSelectedTextRange` and `AXSelectedText`.
  3. Read `AXSelectedTextRange` as `CFRange { location, length }`; reject unless `length == 0` and `location >= expected_utf16.len() as isize`.
  4. Construct `AXValueCreate(kAXValueTypeCFRange, &CFRange { location: caret - len, length: len })`, call `AXUIElementCopyParameterizedAttributeValue(elem, "AXStringForRange", range_val, &mut slice_cf)`, convert to UTF-16, reject if it does not equal `expected_utf16`.
  5. Set `AXSelectedTextRange` to that range (if error → `Rejected`).
  6. Set `AXSelectedText` to `CFString` of `replacement` (if ok → `Applied`; if error → try restoring `AXSelectedTextRange` to `{ caret, 0 }` and return `Unknown`).

- [ ] **Step 3: Implement `crates/app/src/macos/foreground.rs`**

Implement `current() -> FrontApp` reading `NSWorkspace.sharedWorkspace.frontmostApplication` (`processIdentifier`, `bundleIdentifier` lowercased, fallback to `localizedName` lowercased) inside an `AutoreleasePool`.
Implement `observe_activation(callback: extern "C" fn())` registering a tiny ObjC observer class (`CuaWorkspaceObserver`) on `NSWorkspace.sharedWorkspace.notificationCenter` for `"NSWorkspaceDidActivateApplicationNotification"`.

- [ ] **Step 4: Implement `crates/app/src/macos/http.rs`**

Implement `get(host: &str, path: &str, follow: bool) -> Result<Response, String>` invoking `/usr/bin/curl`:
- Common args: `["-sS", "--proto", "=https", "--tlsv1.2", "--connect-timeout", "10", "--max-time", "30", "-A", concat!("cua/", env!("CARGO_PKG_VERSION"))]`.
- When `!follow`: `["-D", "-", "-o", "/dev/null", "--", &url]` → parse status & `Location` via `crate::update::parse_curl_headers(&stdout)`.
- When `follow`: `["-L", "--max-filesize", "8388608", "-D", <tmp_hdr_file>, "-o", <tmp_body_file>, "--", &url]` → read header file + body file (reject if `body.len() > MAX_BODY`), clean up temp files, return `Response { status, location, body }`.

- [ ] **Step 5: Verify no regressions on Linux & commit**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS (note: `macos/` modules will be wired in Task 6 and fully compiled/tested on `macos-14` CI in Task 7).

```bash
git add crates/app/src/macos/ffi.rs crates/app/src/macos/ax.rs crates/app/src/macos/foreground.rs crates/app/src/macos/http.rs
git commit -m "feat(macos): add FFI bindings, AX verified range, NSWorkspace foreground, and curl HTTP"
```

---

### Task 5: macOS Key Injection (`inject.rs`), Menu Bar Tray (`tray.rs`), and Setup/Update (`setup.rs`)

**Files:**
- Create: `crates/app/src/macos/inject.rs`
- Create: `crates/app/src/macos/tray.rs`
- Create: `crates/app/src/macos/setup.rs`

**Interfaces:**
- Consumes: `cua_core::Action`, `crate::common::*`, `crate::install::*`, `crate::update::*`, `macos::ffi`, `macos::ax`, `macos::http`
- Produces (all `#[cfg(target_os = "macos")]`):
  - `macos::inject`:
    - `pub const MAGIC: i64 = 0x6375_6100;`
    - `pub struct Original { pub keycode: u16, pub flags: u64 }`
    - `pub fn send(action: &Action, original: Option<&Original>, breaker: bool) -> bool`
  - `macos::tray`:
    - `pub enum TrayState { WaitingPermission, Mode(bool) }`
    - `pub enum TrayAction { Toggle, OpenConfig, OpenAccessibility, CheckUpdate, Uninstall, Quit }`
    - `pub struct Tray` with `pub fn create(installed: bool, on_action: fn(TrayAction)) -> Option<Tray>`, `pub fn set_state(&self, state: TrayState)`, `pub fn set_available_update(&self, tag: Option<&str>)`, `pub fn show_menu(&self)`
    - `pub fn notify(title: &str, text: &str)`
  - `macos::setup`:
    - `pub struct Opts { pub notify: bool, pub parent: Vec<u32> }`
    - `pub fn config_dir() -> Result<PathBuf, String>`
    - `pub fn is_installed_copy() -> bool`
    - `pub fn install(o: Opts) -> Result<(), String>`
    - `pub fn uninstall(all: bool, o: Opts) -> Result<(), String>`
    - `pub fn update(check: bool, notify: bool) -> Result<(), String>`
    - `pub fn spawn_update_checker(on_available: fn(String))`
    - `pub fn spawn_update() -> Result<(), String>`
    - `pub fn spawn_uninstall_all() -> Result<(), String>`
    - `pub fn open_config_dir() -> Result<(), String>`
    - `pub fn open_accessibility_settings()`
    - `pub fn message(text: &str, error: bool)`
    - `pub fn ask(text: &str) -> bool`

- [ ] **Step 1: Implement `crates/app/src/macos/inject.rs`**

Create private `CGEventSource` (`kCGEventSourceStatePrivate`). Helper functions:
- `post_key(src, keycode, flags, down)` setting `kCGEventSourceUserData = MAGIC`, `CGEventSetFlags(ev, flags)`, `CGEventPost(kCGHIDEventTap, ev)`.
- `post_unicode_char(src, ch: char)` encoding UTF-16 (1 or 2 `u16`), calling `CGEventKeyboardSetUnicodeString` with `flags = 0` and `MAGIC`, posting down then up.
- `send(action, original, breaker) -> bool`:
  1. If `action.delete > 0`: if `breaker`, post `'~'` then `action.delete + 1` Backspaces (`kvk::DELETE`, `flags = 0`); else `action.delete` Backspaces.
  2. If `action.delete > 0 && !action.insert.is_empty()`: `std::thread::sleep(Duration::from_millis(2))`.
  3. For each `ch` in `action.insert.chars()`: `post_unicode_char(src, ch)`.
  4. If `let Some(o) = original`: `post_key(src, o.keycode, o.flags, true)` + `post_key(src, o.keycode, o.flags, false)`.
  Return `false` if any `CGEventCreateKeyboardEvent` returns null.

- [ ] **Step 2: Implement `crates/app/src/macos/tray.rs`**

- Draw crisp Retina 36×36 px (`NSImage` size 18×18 pt) icons via CoreGraphics bitmap context (`CGBitmapContextCreate` + rounded rect + clean vector letter strokes for `V` in `#FF6A3D`, `E` in `#6B7280`, and `!` in `#D97706`) — zero external image/font parsing dependencies, crisp on Retina & non-Retina, and works identically in light/dark menu bars.
- Register a lightweight ObjC target class (`CuaTrayTarget`) handling:
  - Button click (`sendActionOn:` `LeftMouseUp | RightMouseUp`): check `NSApp.currentEvent.type` and modifier flags — right-click or Ctrl+click pops up the `NSMenu` via `popUpStatusItemMenu:` (building menu dynamically from current `TrayState`, `installed`, and `available_update: Option<String>`), left-click invokes `TrayAction::Toggle` (or `TrayAction::OpenAccessibility` when waiting).
  - Menu item actions dispatching `TrayAction::{Toggle, OpenConfig, OpenAccessibility, CheckUpdate, Uninstall, Quit}`.
- `notify(title, text)` invokes `/usr/bin/osascript -e 'display notification "..." with title "..."'` using `crate::common::escape_applescript` (Review Focus #5).

- [ ] **Step 3: Implement `crates/app/src/macos/setup.rs`**

- Embed `const LOGO_PNG: &[u8] = include_bytes!("../../../../assets/logo.png");` (only compiled under `#[cfg(target_os = "macos")]`).
- Paths:
  - `home_dir()` from `HOME` env var.
  - `config_dir()` = `~/Library/Application Support/cua`
  - `app_bundle_dir()` = `~/Applications/CuaKey.app`
  - `installed_exe()` = `~/Applications/CuaKey.app/Contents/MacOS/cua`
  - `launch_agent_path()` = `~/Library/LaunchAgents/com.truongletann.cuakey.plist`
- `install(o)`:
  1. Unload existing LaunchAgent (`launchctl bootout gui/<uid> <plist>`, ignore error if not loaded) and stop other `cua` instances (via `stop_others` reading lock PID / `pkill` excluding self and `o.parent`).
  2. Create `~/Applications/CuaKey.app/Contents/{MacOS,Resources}`; copy `current_exe` to `Contents/MacOS/cua` via temp file + atomic `rename` (chmod `0755`); write `Info.plist` via `install::info_plist(env!("CARGO_PKG_VERSION"))`; write `Resources/AppIcon.icns` via `install::icns_from_png(LOGO_PNG)`.
  3. Run `/usr/bin/codesign --force --sign - --identifier com.truongletann.cuakey <app_bundle>` (log warning on error, don't abort install if unavailable).
  4. Create symlink `~/.local/bin/cua` → `installed_exe`; also if `/opt/homebrew/bin` or `/usr/local/bin` exists and is writable, symlink `cua` there too; otherwise print a 1-line PATH hint if `~/.local/bin` isn't in `PATH`.
  5. Write `LaunchAgent` plist via `install::launch_agent_plist(&installed_exe)` and load via `launchctl bootstrap gui/<uid> <plist>` (fallback `launchctl load -w <plist>`).
  6. If `!ax::is_trusted(false)`, call `ax::is_trusted(true)` and print/show Accessibility guidance in Vietnamese.
- `uninstall(all, o)`:
  1. `launchctl bootout`, remove plist, stop other `cua` processes.
  2. If `all`: remove `config_dir`, remove symlinks in `~/.local/bin/cua`, `/opt/homebrew/bin/cua`, `/usr/local/bin/cua` that resolve to `CuaKey.app`, and remove `~/Applications/CuaKey.app`.
- `update(check, notify)` & `spawn_update_checker`:
  - `fetch_latest_tag() -> Result<String, String>` queries `/{REPO}/releases/latest` (`follow = false`).
  - `update`: compares `is_newer(&tag, &current_version())`, downloads `RELEASE_ASSET` + `.sig`, verifies `ed25519` (`update::verify`), writes temp binary `chmod 0755`, runs `<tmp>/cua install --parent <pid>` (with `--notify` if `notify`), reminds user to re-toggle Accessibility if macOS prompts.
  - `spawn_update_checker`: if `!is_installed_copy()` return immediately; spawns thread sleeping 3 min then polling `fetch_latest_tag()` every 24h; when `is_newer` and tag differs from last notified tag, calls `tray::notify("CuaKey", ...)` and dispatches `on_available(tag)` to update the Menu Bar menu label to `"Cập nhật lên {tag}…"` (**never** installs automatically!).
- `open_config_dir()` creates `config_dir` if needed and spawns `/usr/bin/open <dir>`.
- `open_accessibility_settings()` spawns `/usr/bin/open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"`.
- `message()` and `ask()` via `/usr/bin/osascript` using `common::escape_applescript` (safe from any thread without AppKit main-thread deadlock!).

- [ ] **Step 4: Verify no regressions on Linux & commit**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS.

```bash
git add crates/app/src/macos/inject.rs crates/app/src/macos/tray.rs crates/app/src/macos/setup.rs
git commit -m "feat(macos): add CGEventPost injector, NSStatusBar tray, and app-bundle setup/update"
```

---

### Task 6: macOS Main Event Loop (`macos/mod.rs`) & `main.rs` Wiring

**Files:**
- Create: `crates/app/src/macos/mod.rs`
- Modify: `crates/app/src/main.rs`

**Interfaces:**
- Consumes: `cua_core::{Action, BoundaryKind, Engine, Config}`, `crate::apps::*`, `crate::common::*`, `crate::keys::{Kind, mac::*}`, `macos::{ffi, ax, foreground, inject, tray, setup}`
- Produces:
  - `macos::run(debug: bool, config: cua_core::Config, saved_apps: HashMap<String, bool>) -> Result<(), String>`
  - `macos::is_tty() -> bool`
  - `macos::learn_file() -> Result<PathBuf, String>`
  - `macos::apps_file() -> Result<PathBuf, String>`
  - `macos::setup::{install, uninstall, update, config_dir, message}` wired into `crates/app/src/main.rs` under `#[cfg(target_os = "macos")]`

- [ ] **Step 1: Implement `crates/app/src/macos/mod.rs`**

Wire the complete macOS runtime:
- `single_instance()` acquiring non-blocking exclusive `flock(LOCK_EX | LOCK_NB)` on `config_dir()/cua.lock` (or `cua-test.lock` when `common::test_mode()`), writing PID to lock file (so `setup::stop_others` can stop running instances cleanly), keeping file descriptor open for process lifetime.
- Background `SaveWorker` thread (`mpsc::Sender<SaveJob>`) handling `SaveJob::Apps(HashMap<String, bool>)`, `SaveJob::Learn(String)`, and `SaveJob::FlushAndStop` so the `CGEventTap` callback NEVER blocks on disk I/O.
- `State` struct matching Windows semantics (`engine`, `vietnamese`, `toggle: keys::mac::ToggleDetector`, `apps: AppModes`, `app`, `last_pid`, `generation`, `post_space_meta: Option<(i32, u64)>`, `esc_swallowed`, `secure_app_focus`, `debug`).
- `NSApplication.sharedApplication` initialized with `setActivationPolicy:(NSApplicationActivationPolicyAccessory)` (no Dock icon), `Tray::create`, `foreground::observe_activation`, and termination/signal handlers (`SIGTERM`/`SIGINT` + `NSApplicationWillTerminateNotification`) flushing dirty `learn.tsv` before exit.
- Accessibility gate & lazy `CGEventTap`:
  - If `ax::is_trusted(false)`: call `attach_event_tap()` immediately and set `TrayState::Mode(vietnamese)`.
  - Else: call `ax::is_trusted(true)` once, set `TrayState::WaitingPermission`, print clear message if `debug`, and schedule a 1.5s `CFRunLoopTimer` on `CFRunLoopGetMain()` checking `ax::is_trusted(false)`. As soon as it returns `true`, invalidate the timer, call `attach_event_tap()`, sync `follow_foreground()`, and update `TrayState::Mode(...)`.
- `CGEventTap` callback (`tap_callback`):
  - `kCGEventTapDisabledByTimeout | kCGEventTapDisabledByUserInput` → `CGEventTapEnable(tap, true)` + `st.invalidate()` + return event.
  - `CGEventGetIntegerValueField(ev, kCGEventSourceUserData) == inject::MAGIC` → return event untouched.
  - MouseDown (`Left | Right | Other`) → `st.invalidate()` + `st.toggle.cancel()` + return event.
  - `FlagsChanged` → extract `cmd`, `shift`, `ctrl`, `option`; call `st.toggle.on_flags(cmd, shift, ctrl || option)`; if `true`, toggle mode, update tray, enqueue `SaveJob::Apps`.
  - `KeyDown` / `KeyUp`:
    - External synthetic `KeyDown` (`CGEventGetIntegerValueField(ev, kCGEventSourceUnixProcessID) != 0 && !common::test_mode()`) → `st.invalidate()` + return event.
    - If `ax::is_secure_input() || st.secure_app_focus`: `st.invalidate()` + return event.
    - On `KeyDown`, call `st.toggle.on_key_down()`, `st.follow_foreground()`, classify via `keys::mac::classify(keycode, unicode, mods)`, run `cua_core::Engine` (handling `Esc` auto-repeat, `Esc` after Space strictly via `ax::replace_verified` when `apps::is_verified_range_app(&st.app)`, and normal replacement via `inject::send`), enqueue `SaveJob::Learn` if dirty; return `null_mut()` when swallowed/replaced or `ev` when passed through.
- Start `setup::spawn_update_checker` (when `!debug && !common::test_mode()`) which posts update tag back to main runloop (`dispatch_async_f` or `performSelectorOnMainThread`) to call `tray.set_available_update(Some(&tag))`.
- Enter `[NSApp run]`, and on return flush dirty learning + stop `SaveWorker` + clean up tap.

- [ ] **Step 2: Wire `macos` module into `crates/app/src/main.rs`**

- Declare `#[cfg(target_os = "macos")] mod macos;`
- Provide OS-tailored `HELP` text (`#[cfg(target_os = "macos")]` showing `~/Library/Application Support/cua/`, `Cmd+Shift`, `macOS`; keeping Windows `HELP` unchanged).
- Implement `#[cfg(target_os = "macos")]` dispatch functions (`run`, `install`, `uninstall`, `update`, `learn`, `offer_install` → `false`, `show_error`) and narrow the fallback stub to `#[cfg(not(any(windows, target_os = "macos")))]`.
- Use `macos::is_tty()` for `has_console` on macOS.

- [ ] **Step 3: Run workspace tests and clippy on Linux**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS, 0 warnings.

- [ ] **Step 4: Commit**

```bash
git add crates/app/src/macos/mod.rs crates/app/src/main.rs
git commit -m "feat(macos): implement CGEventTap runloop and wire macOS CLI dispatch"
```

---

### Task 7: macOS Installer Script, GitHub Actions CI & Documentation

**Files:**
- Create: `scripts/install.sh`
- Create: `.github/workflows/ci.yml`
- Modify: `README.md`
- Modify: `CLAUDE.md`

**Interfaces:**
- Consumes: `cua-macos-universal` binary & `cua install` CLI
- Produces:
  - `scripts/install.sh` (executable POSIX sh 1-line installer)
  - `.github/workflows/ci.yml` (Linux + Windows + macOS `aarch64` & `x86_64` Universal Binary CI with < 2 MB size check)
  - Updated `README.md` and `CLAUDE.md`

- [ ] **Step 1: Create `scripts/install.sh`**

Write POSIX `sh` script (`chmod +x`):
- Checks `uname -s == Darwin` (exits cleanly with message otherwise).
- Uses `mktemp -d` with `trap 'rm -rf "$tmp"' EXIT INT TERM`.
- Downloads `https://github.com/truongletann/cuakey/releases/latest/download/cua-macos-universal` via `curl -fsSL`.
- Strips `com.apple.quarantine` via `xattr -d com.apple.quarantine "$bin" 2>/dev/null || true`, `chmod +x "$bin"`.
- Executes `"$bin" install` and prints Vietnamese completion summary (`Cmd+Shift` toggle, Menu Bar icon `V`, CLI commands).

- [ ] **Step 2: Create `.github/workflows/ci.yml`**

Workflow triggered on `push` (`main`) and `pull_request` + `workflow_dispatch`:
- `linux` (`ubuntu-latest`): `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`.
- `windows` (`windows-latest`): `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo build --release -p cua --target-dir target/dist`.
- `macos` (`macos-14`):
  - `rustup target add aarch64-apple-darwin x86_64-apple-darwin`
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo build --release -p cua --target aarch64-apple-darwin --target-dir target/dist`
  - `cargo build --release -p cua --target x86_64-apple-darwin --target-dir target/dist`
  - `lipo -create target/dist/aarch64-apple-darwin/release/cua target/dist/x86_64-apple-darwin/release/cua -output target/dist/cua-macos-universal`
  - Size assertion: fail if `stat -f%z target/dist/cua-macos-universal` > `2097152` (2 MB hard cap) and print per-slice & universal sizes.
  - Upload `target/dist/cua-macos-universal` via `actions/upload-artifact@v4`.

- [ ] **Step 3: Update `README.md` and `CLAUDE.md`**

- `README.md`: add macOS badge, macOS 1-line install (`curl -fsSL https://raw.githubusercontent.com/truongletann/cuakey/main/scripts/install.sh | sh`), Accessibility permission note, `Cmd+Shift` shortcut, `~/Library/Application Support/cua/` paths, and notify-only background update note for macOS.
- `CLAUDE.md`: document `crates/app/src/macos/` alongside `win/` and add `cua-macos-universal` + `.sig` to the release checklist.

- [ ] **Step 4: Run all local validations**

Run:
```bash
sh -n scripts/install.sh
python3 -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml'))" 2>/dev/null || grep -E '^jobs:|^  (linux|windows|macos):' .github/workflows/ci.yml
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All commands exit 0 with zero errors or warnings.

- [ ] **Step 5: Commit**

```bash
git add scripts/install.sh .github/workflows/ci.yml README.md CLAUDE.md
git commit -m "chore(macos): add install.sh, multi-OS CI workflow with universal build, and docs"
```
