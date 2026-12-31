//! Cài đặt `~/Applications/CuaKey.app`, LaunchAgent, cập nhật (`cua update`), và hộp thoại macOS.

use std::fs::{DirBuilder, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::common::{current_version, escape_applescript};
use crate::install::{LAUNCH_AGENT_LABEL, icns_from_png, info_plist, launch_agent_plist};
use crate::update::{RELEASE_ASSET, REPO, is_newer, tag_from_location, verify};

use super::{ffi, http, tray};

const LOGO_PNG: &[u8] = include_bytes!("../../../../assets/logo.png");
const ACCESSIBILITY_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
const INSTALLED_MSG: &str = "Đã cài CuaKey vào ~/Applications/CuaKey.app. Biểu tượng V ở Menu Bar; Cmd+Shift để chuyển Anh/Việt. CuaKey sẽ tự chạy mỗi lần đăng nhập macOS.";
const ACCESSIBILITY_HINT: &str = "Nếu cài lần đầu, hãy cấp quyền Accessibility cho CuaKey trong System Settings -> Privacy & Security -> Accessibility (bật công tắc CuaKey).";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Tùy chọn chung cho `install` / `uninstall`.
#[derive(Clone, Default)]
pub struct Opts {
    /// Hiện hộp thoại báo kết quả (khi gọi từ Menu Bar, không có terminal).
    pub notify: bool,
    /// PID tiến trình cha đang chờ lệnh kết thúc — không được dừng nó.
    pub parent: Vec<u32>,
}

/// Thư mục tạm quyền `0o700` tự xóa sạch khi ra khỏi phạm vi.
struct PrivateTempDir(PathBuf);

impl PrivateTempDir {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for _ in 0..64 {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("{prefix}-{pid}-{nanos}-{seq}"));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("không tạo được thư mục tạm: {e}")),
            }
        }
        Err("không tạo được thư mục tạm duy nhất".into())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "thiếu biến môi trường HOME".into())
}

/// Thư mục cấu hình trên macOS: `~/Library/Application Support/cua`.
pub fn config_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?
        .join("Library")
        .join("Application Support")
        .join("cua"))
}

fn app_bundle_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join("Applications").join("CuaKey.app"))
}

fn installed_exe() -> Result<PathBuf, String> {
    Ok(app_bundle_dir()?.join("Contents").join("MacOS").join("cua"))
}

fn launch_agent_path() -> Result<PathBuf, String> {
    Ok(home_dir()?
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LAUNCH_AGENT_LABEL}.plist")))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Đang chạy từ bản đã cài (`~/Applications/CuaKey.app/Contents/MacOS/cua`) hay chưa.
pub fn is_installed_copy() -> bool {
    match (std::env::current_exe(), installed_exe()) {
        (Ok(exe), Ok(target)) => same_file(&exe, &target),
        _ => false,
    }
}

fn gui_domain() -> String {
    // SAFETY: `getuid` không có tiền điều kiện.
    let uid = unsafe { ffi::getuid() };
    format!("gui/{uid}")
}

fn bootout_agent(plist: &Path) {
    let domain = gui_domain();
    let ok = Command::new("/bin/launchctl")
        .args(["bootout", &domain])
        .arg(plist)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        let service = format!("{domain}/{LAUNCH_AGENT_LABEL}");
        let _ = Command::new("/bin/launchctl")
            .args(["bootout", &service])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn bootstrap_agent(plist: &Path) -> Result<(), String> {
    let domain = gui_domain();
    let run_bootstrap = || {
        Command::new("/bin/launchctl")
            .args(["bootstrap", &domain])
            .arg(plist)
            .output()
            .map_err(|e| format!("không chạy được launchctl: {e}"))
    };
    let first = run_bootstrap()?;
    if first.status.success() {
        return Ok(());
    }
    // `launchctl bootout` trước đó có thể giải phóng dịch vụ bất đồng bộ; thử lại một lần sau 200 ms.
    std::thread::sleep(Duration::from_millis(200));
    let retry = run_bootstrap()?;
    if retry.status.success() {
        return Ok(());
    }
    let fallback = Command::new("/bin/launchctl")
        .args(["load", "-w"])
        .arg(plist)
        .output()
        .map_err(|e| format!("không chạy được launchctl: {e}"))?;
    if fallback.status.success() {
        return Ok(());
    }
    let err1 = String::from_utf8_lossy(&retry.stderr).trim().to_string();
    let err2 = String::from_utf8_lossy(&fallback.stderr).trim().to_string();
    Err(format!("launchctl thất bại: {err1}; fallback: {err2}"))
}

fn process_alive(pid: i32) -> bool {
    // SAFETY: gửi tín hiệu 0 chỉ kiểm tra tiến trình có tồn tại hay không.
    unsafe { ffi::kill(pid, 0) == 0 }
}

/// Đọc PID từ file khóa chỉ khi một tiến trình `cua` khác thực sự đang giữ `flock` trên đó
/// (tránh gửi tín hiệu nhầm tới PID tái sử dụng từ file khóa cũ bị bỏ lại sau crash).
fn locked_instance_pid(lock_path: &Path) -> Option<u32> {
    let mut file = File::open(lock_path).ok()?;
    // SAFETY: `file.as_raw_fd()` là file descriptor hợp lệ còn mở suốt lời gọi `flock`.
    let acquired = unsafe { ffi::flock(file.as_raw_fd(), ffi::LOCK_EX | ffi::LOCK_NB) == 0 };
    if acquired {
        return None;
    }
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    text.split_whitespace()
        .next()
        .and_then(|s| s.parse::<u32>().ok())
}

/// Dừng các tiến trình `cua` khác đang chạy (trừ tiến trình hiện tại và danh sách `parent`).
fn stop_others(parent: &[u32]) {
    let self_pid = std::process::id();
    let mut pids: Vec<i32> = Vec::new();
    let mut push_pid = |raw: u32| {
        if raw <= 1 || raw == self_pid || parent.contains(&raw) {
            return;
        }
        if let Ok(pid) = i32::try_from(raw)
            && !pids.contains(&pid)
        {
            pids.push(pid);
        }
    };

    if let Ok(dir) = config_dir()
        && let Some(pid) = locked_instance_pid(&dir.join("cua.lock"))
    {
        push_pid(pid);
    }

    // SAFETY: `getuid` không có tiền điều kiện.
    let uid = unsafe { ffi::getuid() }.to_string();
    if let Ok(out) = Command::new("/usr/bin/pgrep")
        .args(["-u", &uid, "-x", "cua"])
        .output()
        && out.status.success()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            if let Ok(pid) = line.trim().parse::<u32>() {
                push_pid(pid);
            }
        }
    }

    if pids.is_empty() {
        return;
    }

    for &pid in &pids {
        // SAFETY: `pid > 1`, khác tiến trình hiện tại và `parent`; gửi `SIGTERM` để thoát sạch.
        unsafe {
            let _ = ffi::kill(pid, ffi::SIGTERM);
        }
    }

    // Chờ tối đa ~1 giây để tiến trình cũ kịp ghi `learn.tsv` rồi mới dùng `SIGKILL`.
    for _ in 0..20 {
        if pids.iter().all(|&pid| !process_alive(pid)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    for &pid in &pids {
        if process_alive(pid) {
            // SAFETY: tiến trình `cua` cũ không thoát sau `SIGTERM`; buộc dừng bằng `SIGKILL`.
            unsafe {
                let _ = ffi::kill(pid, ffi::SIGKILL);
            }
        }
    }
}

/// Chép `src` vào `dst` qua file tạm cùng thư mục + `chmod 0755` + đổi tên nguyên tử.
fn atomic_install_binary(src: &Path, dst: &Path) -> Result<(), String> {
    let parent = dst
        .parent()
        .ok_or_else(|| format!("đường dẫn đích không hợp lệ: {}", dst.display()))?;
    let tmp = parent.join(format!(".cua.tmp.{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    if let Err(e) = std::fs::copy(src, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("không chép được binary: {e}"));
    }
    if let Err(e) = std::fs::set_permissions(&tmp, Permissions::from_mode(0o755)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("không đặt được quyền thực thi 0755: {e}"));
    }
    if let Err(e) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("không thay được binary {}: {e}", dst.display()));
    }
    Ok(())
}

/// Tạo hoặc cập nhật symlink `link -> target` một cách nguyên tử trong cùng thư mục.
fn replace_symlink(link: &Path, target: &Path) -> Result<(), String> {
    let parent = link
        .parent()
        .ok_or_else(|| format!("đường dẫn symlink không hợp lệ: {}", link.display()))?;
    let tmp = parent.join(format!(".cua-link.tmp.{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    symlink(target, &tmp).map_err(|e| format!("không tạo được symlink {}: {e}", link.display()))?;
    if let Err(e) = std::fs::rename(&tmp, link) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "không cập nhật được symlink {}: {e}",
            link.display()
        ));
    }
    Ok(())
}

fn symlink_points_to_bundle(link: &Path, bundle: &Path, exe: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(link) else {
        return false;
    };
    if !meta.file_type().is_symlink() {
        return false;
    }
    if same_file(link, exe) {
        return true;
    }
    std::fs::read_link(link).is_ok_and(|target| target == exe || target.starts_with(bundle))
}

fn is_dir_in_path(dir: &Path) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    let canonical_dir = dir.canonicalize().ok();
    std::env::split_paths(&path_var).any(|p| {
        p == dir
            || canonical_dir
                .as_deref()
                .is_some_and(|c| p.canonicalize().ok().as_deref() == Some(c))
    })
}

/// Hộp thoại thông báo an toàn trên mọi luồng thông qua `/usr/bin/osascript`.
pub fn message(text: &str, error: bool) {
    let icon = if error { "stop" } else { "note" };
    let script = format!(
        "display dialog \"{}\" with title \"CuaKey\" buttons {{\"OK\"}} default button \"OK\" with icon {icon}",
        escape_applescript(text),
    );
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Hộp thoại hỏi Có/Không an toàn trên mọi luồng thông qua `/usr/bin/osascript`.
pub fn ask(text: &str) -> bool {
    let script = format!(
        "button returned of (display dialog \"{}\" with title \"CuaKey\" buttons {{\"Không\", \"Có\"}} default button \"Có\" cancel button \"Không\" with icon note)",
        escape_applescript(text),
    );
    let Ok(out) = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
    else {
        return false;
    };
    out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "Có"
}

/// Mở thư mục cấu hình `~/Library/Application Support/cua` trong Finder.
pub fn open_config_dir() -> Result<(), String> {
    let dir = config_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("không tạo được thư mục cấu hình: {e}"))?;
    Command::new("/usr/bin/open")
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("không mở được thư mục cấu hình: {e}"))
}

/// Mở thẳng mục Privacy & Security -> Accessibility trong System Settings.
pub fn open_accessibility_settings() {
    let _ = Command::new("/usr/bin/open").arg(ACCESSIBILITY_URL).spawn();
}

/// Từ Menu Bar: chạy `cua update --notify` ở tiến trình riêng (nhóm tiến trình mới để không bị
/// `launchctl bootout` dừng giữa chừng khi LaunchAgent cũ bị gỡ).
pub fn spawn_update() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(exe)
        .args(["update", "--notify"])
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Từ Menu Bar: chạy `cua uninstall --all --notify` ở tiến trình riêng (nhóm tiến trình mới để
/// không bị `launchctl bootout` dừng giữa chừng).
pub fn spawn_uninstall_all() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(exe)
        .args(["uninstall", "--all", "--notify"])
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Cài `~/Applications/CuaKey.app`, ký ad-hoc, tạo symlink CLI, và đăng ký LaunchAgent.
pub fn install(o: Opts) -> Result<(), String> {
    let bundle = app_bundle_dir()?;
    let contents = bundle.join("Contents");
    let macos_dir = contents.join("MacOS");
    let resources_dir = contents.join("Resources");
    let target_exe = installed_exe()?;
    let plist_path = launch_agent_path()?;
    let current = std::env::current_exe().map_err(|e| e.to_string())?;

    // 1. Gỡ LaunchAgent đang chạy (nếu có) và dừng các bản `cua` khác.
    bootout_agent(&plist_path);
    stop_others(&o.parent);

    // 2. Tạo cấu trúc `.app`, chép binary nguyên tử, ghi `Info.plist` và `AppIcon.icns`.
    std::fs::create_dir_all(&macos_dir)
        .map_err(|e| format!("không tạo được {}: {e}", macos_dir.display()))?;
    std::fs::create_dir_all(&resources_dir)
        .map_err(|e| format!("không tạo được {}: {e}", resources_dir.display()))?;

    if !same_file(&current, &target_exe) {
        atomic_install_binary(&current, &target_exe)?;
    } else {
        let _ = std::fs::set_permissions(&target_exe, Permissions::from_mode(0o755));
    }

    std::fs::write(
        contents.join("Info.plist"),
        info_plist(env!("CARGO_PKG_VERSION")),
    )
    .map_err(|e| format!("không ghi được Info.plist: {e}"))?;
    std::fs::write(resources_dir.join("AppIcon.icns"), icns_from_png(LOGO_PNG))
        .map_err(|e| format!("không ghi được AppIcon.icns: {e}"))?;

    // 3. Ký ad-hoc ổn định định danh `com.truongletann.cuakey` cho TCC Accessibility.
    match Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-", "--identifier", LAUNCH_AGENT_LABEL])
        .arg(&bundle)
        .output()
    {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            eprintln!("cảnh báo: codesign thất bại ({stderr}); tiếp tục cài đặt");
        }
        Err(e) => {
            eprintln!("cảnh báo: không chạy được /usr/bin/codesign ({e}); tiếp tục cài đặt");
        }
    }

    // 4. Tạo symlink `~/.local/bin/cua` và (nếu ghi được) `/opt/homebrew/bin/cua` hoặc `/usr/local/bin/cua`.
    let local_bin = home_dir()?.join(".local").join("bin");
    std::fs::create_dir_all(&local_bin)
        .map_err(|e| format!("không tạo được {}: {e}", local_bin.display()))?;
    replace_symlink(&local_bin.join("cua"), &target_exe)?;

    let mut linked_system_dir: Option<PathBuf> = None;
    for dir in [Path::new("/opt/homebrew/bin"), Path::new("/usr/local/bin")] {
        if !dir.is_dir() {
            continue;
        }
        let link = dir.join("cua");
        let can_write = std::fs::symlink_metadata(&link).is_err()
            || symlink_points_to_bundle(&link, &bundle, &target_exe);
        if can_write && replace_symlink(&link, &target_exe).is_ok() {
            linked_system_dir = Some(dir.to_path_buf());
            break;
        }
    }

    let path_ready =
        is_dir_in_path(&local_bin) || linked_system_dir.as_deref().is_some_and(is_dir_in_path);
    if !path_ready {
        println!(
            "Gợi ý: thêm ~/.local/bin vào PATH để dùng lệnh `cua` trong terminal (vd. export PATH=\"$HOME/.local/bin:$PATH\")."
        );
    }

    // 5. Ghi LaunchAgent plist và nạp vào launchd.
    if let Some(dir) = plist_path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("không tạo được {}: {e}", dir.display()))?;
    }
    std::fs::write(
        &plist_path,
        launch_agent_plist(&target_exe.to_string_lossy()),
    )
    .map_err(|e| format!("không ghi được LaunchAgent plist: {e}"))?;
    bootstrap_agent(&plist_path)?;

    // 6. Để bản `CuaKey.app` vừa khởi chạy tự kiểm tra và xin quyền Accessibility dưới đúng định
    //    danh `com.truongletann.cuakey` thay vì gọi từ tiến trình CLI tạm thời.
    println!("{ACCESSIBILITY_HINT}");
    println!("{INSTALLED_MSG}");
    if o.notify {
        let msg = if !o.parent.is_empty() {
            format!(
                "Đã cập nhật CuaKey lên v{}. Nếu macOS nhắc lại quyền Accessibility, hãy tắt rồi bật lại CuaKey trong System Settings -> Privacy & Security -> Accessibility.",
                env!("CARGO_PKG_VERSION")
            )
        } else {
            format!("{INSTALLED_MSG} {ACCESSIBILITY_HINT}")
        };
        message(&msg, false);
    }
    Ok(())
}

/// Gỡ LaunchAgent, dừng tiến trình đang chạy; khi `all == true` thì xóa luôn cấu hình, symlink và `.app`.
pub fn uninstall(all: bool, o: Opts) -> Result<(), String> {
    let plist_path = launch_agent_path()?;
    bootout_agent(&plist_path);
    if let Err(e) = std::fs::remove_file(&plist_path)
        && e.kind() != ErrorKind::NotFound
    {
        return Err(format!("không xóa được {}: {e}", plist_path.display()));
    }
    stop_others(&o.parent);

    if all {
        let cfg = config_dir()?;
        if let Err(e) = std::fs::remove_dir_all(&cfg)
            && e.kind() != ErrorKind::NotFound
        {
            return Err(format!("không xóa được {}: {e}", cfg.display()));
        }

        let bundle = app_bundle_dir()?;
        let exe = installed_exe()?;
        let local_link = home_dir()?.join(".local").join("bin").join("cua");
        for link in [
            local_link,
            PathBuf::from("/opt/homebrew/bin/cua"),
            PathBuf::from("/usr/local/bin/cua"),
        ] {
            if symlink_points_to_bundle(&link, &bundle, &exe) {
                let _ = std::fs::remove_file(&link);
            }
        }

        if let Err(e) = std::fs::remove_dir_all(&bundle)
            && e.kind() != ErrorKind::NotFound
        {
            return Err(format!("không xóa được {}: {e}", bundle.display()));
        }
    }

    let done = if all {
        "Đã gỡ sạch CuaKey (LaunchAgent, cấu hình, symlink và CuaKey.app)."
    } else {
        "Đã gỡ CuaKey khỏi khởi động cùng macOS."
    };
    println!("{done}");
    if o.notify {
        message(done, false);
    }
    Ok(())
}

fn fetch_latest_tag() -> Result<String, String> {
    let latest = http::get("github.com", &format!("/{REPO}/releases/latest"), false)?;
    latest
        .location
        .as_deref()
        .and_then(tag_from_location)
        .map(ToOwned::to_owned)
        .ok_or_else(|| "không đọc được phiên bản mới nhất từ GitHub".into())
}

fn download(path: &str) -> Result<Vec<u8>, String> {
    let r = http::get("github.com", path, true)?;
    if r.status != 200 {
        return Err(format!(
            "tải https://github.com{path} lỗi HTTP {}",
            r.status
        ));
    }
    Ok(r.body)
}

/// Kiểm tra, tải, xác minh chữ ký ed25519 và cài bản mới (`cua update [--check]`).
pub fn update(check: bool, notify: bool) -> Result<(), String> {
    let current = current_version();
    println!("Đang dùng cua {current}. Kiểm tra bản mới trên GitHub…");
    let tag = fetch_latest_tag()?;
    if !is_newer(&tag, &current) {
        let msg = format!("Bạn đang dùng bản mới nhất (v{current}).");
        println!("{msg}");
        if notify {
            message(&msg, false);
        }
        return Ok(());
    }

    let base = format!("/{REPO}/releases/download/{tag}/{RELEASE_ASSET}");
    let exe = download(&base)?;
    let sig = download(&format!("{base}.sig"))
        .map_err(|e| format!("{e}\nBản {tag} không có chữ ký — không cài."))?;
    if !verify(&exe, &sig) {
        return Err(format!(
            "chữ ký của bản {tag} KHÔNG hợp lệ — đã hủy, không cài. Hãy báo tại https://github.com/{REPO}/issues"
        ));
    }
    println!("Đã tải {tag} ({} KB), chữ ký hợp lệ.", exe.len() / 1024);

    if check {
        println!("Chạy `cua update` để cài bản mới.");
        return Ok(());
    }
    if notify
        && !ask(&format!(
            "Có bản mới {tag} (đang dùng v{current}), chữ ký hợp lệ. Cài ngay? Cấu hình và lựa chọn Anh/Việt theo app được giữ nguyên."
        ))
    {
        return Ok(());
    }

    // Ghi binary mới vào thư mục tạm riêng `0o700` với `O_CREAT | O_EXCL` và quyền `0o755`.
    let tmp_dir = PrivateTempDir::new("cua-update")?;
    let bin_path = tmp_dir.path().join("cua");
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o755)
            .open(&bin_path)
            .map_err(|e| format!("không tạo được file tạm bản mới: {e}"))?;
        f.write_all(&exe)
            .map_err(|e| format!("không ghi được bản mới: {e}"))?;
        f.set_permissions(Permissions::from_mode(0o755))
            .map_err(|e| format!("không đặt được quyền thực thi 0755: {e}"))?;
    }

    let mut cmd = Command::new(&bin_path);
    cmd.args(["install", "--parent", &std::process::id().to_string()]);
    if notify {
        cmd.arg("--notify");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("không chạy được bản mới: {e}"))?;
    drop(tmp_dir);

    if !status.success() {
        return Err(format!(
            "cài bản mới thất bại (mã {})",
            status.code().unwrap_or(-1)
        ));
    }
    println!(
        "Đã cập nhật lên {tag}. Nếu macOS nhắc lại quyền Accessibility, hãy tắt rồi bật lại CuaKey trong System Settings."
    );
    Ok(())
}

/// Kiểm tra cập nhật định kỳ ở nền (CHỈ kiểm tra và thông báo — không bao giờ tự tải/tự cài):
/// chờ 3 phút sau khi khởi động rồi lặp lại mỗi 24 giờ; khi phát hiện bản mới sẽ hiện thông báo
/// và gọi `on_available(tag)` để Menu Bar đổi nhãn thành `"Cập nhật lên {tag}…"`.
pub fn spawn_update_checker(on_available: fn(String)) {
    if !is_installed_copy() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3 * 60));
        let mut last_notified: Option<String> = None;
        loop {
            if let Ok(tag) = fetch_latest_tag()
                && is_newer(&tag, &current_version())
                && last_notified.as_deref() != Some(tag.as_str())
            {
                last_notified = Some(tag.clone());
                tray::notify(
                    "CuaKey",
                    &format!(
                        "Có bản mới {tag}. Chọn \"Cập nhật lên {tag}…\" ở biểu tượng CuaKey để cài."
                    ),
                );
                on_available(tag);
            }
            std::thread::sleep(Duration::from_secs(24 * 60 * 60));
        }
    });
}
