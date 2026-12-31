//! `cua install` / `cua uninstall [--all]`.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;

use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
    MessageBoxW, SW_HIDE,
};

use super::wide;
use crate::common::current_version;
use crate::install::{TASK_NAME, task_xml};
use crate::update::{REPO, is_newer, tag_from_location, verify};

use super::http;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

fn env_dir(var: &str) -> Result<PathBuf, String> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .ok_or_else(|| format!("thiếu biến môi trường {var}"))
}

/// Thư mục cài binary: %LOCALAPPDATA%\Programs\cua
pub fn install_dir() -> Result<PathBuf, String> {
    Ok(env_dir("LOCALAPPDATA")?.join("Programs").join("cua"))
}

/// Thư mục cấu hình: %APPDATA%\cua
pub fn config_dir() -> Result<PathBuf, String> {
    Ok(env_dir("APPDATA")?.join("cua"))
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("không chạy được {program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(&out.stderr);
        Err(format!("{program} lỗi: {}", msg.trim()))
    }
}

fn is_admin() -> bool {
    // SAFETY: không có tiền điều kiện.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Chạy lại chính `cua` với quyền Admin (hiện hộp UAC), chờ xong và trả về mã thoát.
fn relaunch_elevated(args: &str) -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (file, params, verb) = (wide(&exe.to_string_lossy()), wide(args), wide("runas"));
    // SAFETY: SHELLEXECUTEINFOW là POD, khởi tạo 0 hợp lệ; các chuỗi sống tới hết hàm.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = SW_HIDE;
    // SAFETY: `info` hợp lệ; hProcess được trả về khi thành công (SEE_MASK_NOCLOSEPROCESS).
    if unsafe { ShellExecuteExW(&mut info) } == 0 || info.hProcess.is_null() {
        return Err("cần quyền Admin (hộp UAC đã bị từ chối)".into());
    }
    let mut code = 1u32;
    // SAFETY: hProcess là handle tiến trình hợp lệ vừa nhận; chờ rồi đọc mã thoát.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        windows_sys::Win32::Foundation::CloseHandle(info.hProcess);
    }
    Ok(code)
}

fn write_task_xml(xml: &str) -> Result<PathBuf, String> {
    // schtasks đọc XML dạng UTF-16 LE có BOM.
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    let path = std::env::temp_dir().join("cua-task.xml");
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Tùy chọn chung cho install/uninstall.
#[derive(Clone, Default)]
pub struct Opts {
    /// Hiện hộp thoại báo kết quả (khi chạy bằng nhấp đúp / từ menu khay, không có terminal).
    pub notify: bool,
    /// PID tiến trình cha đang chờ bản chạy quyền Admin — không được dừng nó.
    pub parent: Vec<u32>,
}

/// Dừng các bản `cua` khác đang chạy (trừ chính tiến trình này và tiến trình cha).
fn stop_others(parent: &[u32]) {
    let mut args = vec!["/F".to_string(), "/IM".into(), "cua.exe".into()];
    for pid in std::iter::once(std::process::id()).chain(parent.iter().copied()) {
        args.push("/FI".into());
        args.push(format!("PID ne {pid}"));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let _ = run("taskkill", &args);
}

/// Chạy lại với quyền Admin, báo PID của mình để bản con không dừng nhầm.
fn elevate(command: &str, parent: &[u32]) -> Result<u32, String> {
    let mut args = command.to_string();
    for pid in parent
        .iter()
        .copied()
        .chain(std::iter::once(std::process::id()))
    {
        args.push_str(&format!(" --parent {pid}"));
    }
    relaunch_elevated(&args)
}

/// Hộp thoại thông báo (dùng khi không có terminal).
pub fn message(text: &str, error: bool) {
    let (text, title) = (wide(text), wide("cua"));
    let icon = if error {
        MB_ICONERROR
    } else {
        MB_ICONINFORMATION
    };
    // SAFETY: chuỗi kết thúc bằng 0, sống suốt lời gọi đồng bộ.
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            icon | MB_SETFOREGROUND,
        )
    };
}

/// Hỏi Có/Không. Trả về true nếu chọn Có.
pub fn ask(text: &str) -> bool {
    let (text, title) = (wide(text), wide("cua"));
    // SAFETY: chuỗi kết thúc bằng 0, sống suốt lời gọi đồng bộ.
    let r = unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND,
        )
    };
    r == IDYES
}

/// Đang chạy bản đã cài (trong %LOCALAPPDATA%\Programs\cua) hay chưa.
pub fn is_installed_copy() -> bool {
    match (std::env::current_exe(), install_dir()) {
        (Ok(exe), Ok(dir)) => same_file(&exe, &dir.join("cua.exe")),
        _ => false,
    }
}

/// Từ menu khay: chạy `cua uninstall --all` ở tiến trình riêng (không chặn luồng hook).
pub fn spawn_uninstall_all() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(exe)
        .args(["uninstall", "--all", "--notify"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Từ menu khay: chạy `cua update --notify` ở tiến trình riêng (mạng chậm không chặn luồng hook).
pub fn spawn_update() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(exe)
        .args(["update", "--notify"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

const INSTALLED_MSG: &str = "Đã cài cua. Icon V ở khay hệ thống; Ctrl+Shift để chuyển Anh/Việt.\ncua sẽ tự chạy mỗi lần đăng nhập Windows.";

pub fn install(o: Opts) -> Result<(), String> {
    if !is_admin() {
        return match elevate("install", &o.parent)? {
            0 => {
                println!("{INSTALLED_MSG}");
                if o.notify {
                    message(INSTALLED_MSG, false);
                }
                Ok(())
            }
            c => Err(format!("cài đặt thất bại (mã {c})")),
        };
    }
    let dir = install_dir()?;
    let target = dir.join("cua.exe");
    let current = std::env::current_exe().map_err(|e| e.to_string())?;

    stop_others(&o.parent);
    if !same_file(&current, &target) {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        replace_exe(&current, &target)?;
    }

    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let xml = write_task_xml(&task_xml(&target.to_string_lossy(), &user))?;
    let result = run(
        "schtasks",
        &[
            "/Create",
            "/TN",
            TASK_NAME,
            "/XML",
            &xml.to_string_lossy(),
            "/F",
        ],
    );
    let _ = std::fs::remove_file(&xml);
    result?;
    run("schtasks", &["/Run", "/TN", TASK_NAME])?;
    if let Err(e) = super::user_path::add(&dir.to_string_lossy()) {
        eprintln!("cảnh báo: không thêm được vào PATH ({e}); dùng đường dẫn đầy đủ tới cua.exe");
    }
    println!("Đã cài vào {}", target.display());
    // Chạy thẳng với quyền Admin (không có tiến trình cha chờ) thì tự báo.
    if o.notify && o.parent.is_empty() {
        message(INSTALLED_MSG, false);
    }
    Ok(())
}

const OLD_EXE: &str = "cua.old.exe";

/// Chép `src` thành `target` kể cả khi `target` đang chạy (vd. `cua update` gọi từ chính bản
/// đã cài): Windows không cho ghi đè file .exe đang chạy nhưng cho đổi tên, nên đổi bản cũ
/// thành `cua.old.exe` rồi mới chép. Tiến trình cũ vẫn chạy tiếp từ file đã đổi tên.
fn replace_exe(src: &Path, target: &Path) -> Result<(), String> {
    let old = target.with_file_name(OLD_EXE);
    if target.exists() {
        // Còn sót bản cũ từ lần trước thì bỏ (nếu vẫn bị khóa thì đổi tên sẽ báo lỗi bên dưới).
        let _ = std::fs::remove_file(&old);
        std::fs::rename(target, &old)
            .map_err(|e| format!("không đổi tên được bản cũ {}: {e}", target.display()))?;
    }
    if let Err(e) = std::fs::copy(src, target) {
        // Trả bản cũ về chỗ cũ để không mất cua.exe.
        let _ = std::fs::rename(&old, target);
        return Err(format!("không chép được binary: {e}"));
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}

/// Xóa `cua.old.exe` còn sót (bản cũ đang chạy lúc cập nhật nên chưa xóa được) và các thư mục
/// tạm `cua-update-*` (tự cập nhật: tiến trình cũ bị dừng trước khi kịp dọn).
pub fn cleanup_old_exe(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(OLD_EXE));
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("cua-update-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub fn uninstall(all: bool, o: Opts) -> Result<(), String> {
    let done = if all {
        "Đã gỡ sạch cua (khởi động cùng Windows, cấu hình, file cua.exe)."
    } else {
        "Đã gỡ cua khỏi khởi động cùng Windows."
    };
    if !is_admin() {
        let command = if all { "uninstall --all" } else { "uninstall" };
        return match elevate(command, &o.parent)? {
            0 => {
                println!("{done}");
                if o.notify {
                    message(done, false);
                }
                Ok(())
            }
            c => Err(format!("gỡ cài đặt thất bại (mã {c})")),
        };
    }
    stop_others(&o.parent);
    // Task có thể chưa từng được tạo: bỏ qua lỗi.
    let _ = run("schtasks", &["/Delete", "/TN", TASK_NAME, "/F"]);
    if all {
        let _ = std::fs::remove_dir_all(config_dir()?);
        let dir = install_dir()?;
        let _ = super::user_path::remove(&dir.to_string_lossy());
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // File .exe còn đang chạy (cả tiến trình cha đang hiện thông báo) nên chưa xóa được:
        // nhờ cmd thử lại mỗi giây, tối đa ~60 giây, xóa xong thì dừng.
        let (d, e) = (dir.display(), exe.display());
        let script = format!(
            "for /L %i in (1,1,60) do @(ping -n 2 127.0.0.1 >nul & rmdir /S /Q \"{d}\" 2>nul & del /F /Q \"{e}\" 2>nul & if not exist \"{d}\" if not exist \"{e}\" exit)"
        );
        Command::new("cmd")
            .raw_arg(format!("/C {script}"))
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    println!("{done}");
    if o.notify && o.parent.is_empty() {
        message(done, false);
    }
    Ok(())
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

/// Bản phát hành mới đã tải và kiểm chữ ký.
pub struct Release {
    pub tag: String,
    exe: Vec<u8>,
}

/// Tìm bản mới nhất trên GitHub Releases; nếu mới hơn `current` thì tải `cua.exe` + `cua.exe.sig`
/// và kiểm chữ ký bằng khóa công khai nhúng sẵn. `Ok(None)`: đang dùng bản mới nhất.
fn fetch_newer(current: &str) -> Result<Option<Release>, String> {
    let latest = http::get("github.com", &format!("/{REPO}/releases/latest"), false)?;
    let tag = latest
        .location
        .as_deref()
        .and_then(tag_from_location)
        .ok_or("không đọc được phiên bản mới nhất từ GitHub")?
        .to_string();
    if !is_newer(&tag, current) {
        return Ok(None);
    }
    let base = format!("/{REPO}/releases/download/{tag}/cua.exe");
    let exe = download(&base)?;
    let sig = download(&format!("{base}.sig"))
        .map_err(|e| format!("{e}\nBản {tag} không có chữ ký — không cài."))?;
    if !verify(&exe, &sig) {
        return Err(format!(
            "chữ ký của bản {tag} KHÔNG hợp lệ — đã hủy, không cài. Hãy báo tại https://github.com/{REPO}/issues"
        ));
    }
    Ok(Some(Release { tag, exe }))
}

/// Ghi bản mới ra thư mục tạm rồi cho nó tự cài (dừng bản cũ, chép đè, đăng ký lại, khởi động).
/// `parent`: PID cần giữ sống để nhận kết quả (lệnh `cua update` ở terminal).
fn install_release(r: &Release, parent: Option<u32>, notify: bool) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("cua-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("cua.exe");
    std::fs::write(&path, &r.exe).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&path);
    cmd.arg("install");
    if let Some(pid) = parent {
        cmd.args(["--parent", &pid.to_string()]);
    }
    if notify {
        cmd.arg("--notify");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("không chạy được bản mới: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    match status? {
        s if s.success() => Ok(()),
        s => Err(format!(
            "cài bản mới thất bại (mã {})",
            s.code().unwrap_or(-1)
        )),
    }
}

/// `cua update`: tải bản mới nhất, kiểm chữ ký rồi cài (thay bản cũ, giữ cấu hình).
/// `check`: chỉ kiểm tra và tải thử, không cài. `notify`: chạy từ menu khay (không có terminal)
/// → báo kết quả bằng hộp thoại và hỏi trước khi cài.
pub fn update(check: bool, notify: bool) -> Result<(), String> {
    let current = current_version();
    println!("Đang dùng cua {current}. Kiểm tra bản mới trên GitHub…");
    let Some(release) = fetch_newer(&current)? else {
        let msg = format!("Bạn đang dùng bản mới nhất (v{current}).");
        println!("{msg}");
        if notify {
            message(&msg, false);
        }
        return Ok(());
    };
    let tag = &release.tag;
    println!(
        "Đã tải {tag} ({} KB), chữ ký hợp lệ.",
        release.exe.len() / 1024
    );
    if check {
        println!("Chạy `cua update` để cài bản mới.");
        return Ok(());
    }
    if notify
        && !ask(&format!(
            "Có bản mới {tag} (đang dùng v{current}), chữ ký hợp lệ.\n\nCài ngay? Gõ tắt và lựa chọn Anh/Việt theo app được giữ nguyên."
        ))
    {
        return Ok(());
    }
    // Giữ PID mình để bản mới không dừng nhầm tiến trình đang chờ kết quả.
    install_release(&release, Some(std::process::id()), notify)?;
    println!("Đã cập nhật lên {tag}.");
    Ok(())
}

/// File đánh dấu vừa tự cập nhật: bản mới đọc lúc khởi động để báo "Đã cập nhật lên vX".
fn updated_marker() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("updated.txt"))
}

/// Bản vừa được tự cập nhật lên (nếu đúng là bản đang chạy), rồi xóa dấu.
pub fn take_updated_marker() -> Option<String> {
    let path = updated_marker().ok()?;
    let tag = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let tag = tag.trim().to_string();
    (tag == concat!("v", env!("CARGO_PKG_VERSION"))).then_some(tag)
}

/// Tự cập nhật ngầm (chạy ở luồng riêng của bản đã cài): kiểm tra sau khi khởi động 3 phút rồi
/// mỗi 24 giờ; có bản mới có chữ ký hợp lệ thì tự cài. Tiến trình này chạy quyền Admin (Task
/// Scheduler) nên không hiện UAC; bản mới sẽ dừng tiến trình này và khởi động lại bộ gõ.
pub fn spawn_auto_update() {
    if !is_admin() || !is_installed_copy() {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(3 * 60));
        loop {
            if let Ok(Some(release)) = fetch_newer(&current_version())
                && let Ok(marker) = updated_marker()
            {
                let _ = std::fs::create_dir_all(config_dir().unwrap_or_default());
                let _ = std::fs::write(&marker, &release.tag);
                if install_release(&release, None, false).is_err() {
                    let _ = std::fs::remove_file(&marker);
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(24 * 60 * 60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thay được file .exe đang chạy (tình huống `cua update` chạy từ chính bản đã cài).
    #[test]
    fn thay_exe_dang_chay() {
        let dir = std::env::temp_dir().join(format!("cua-test-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("cua.exe");
        let ping = PathBuf::from(std::env::var("SystemRoot").unwrap())
            .join("System32")
            .join("ping.exe");
        std::fs::copy(&ping, &target).unwrap();
        // Chạy file đích để Windows khóa nó, như bản cua đang chạy.
        let mut running = Command::new(&target)
            .args(["-n", "5", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));

        let new = dir.join("moi.exe");
        std::fs::write(&new, b"ban moi").unwrap();
        let result = replace_exe(&new, &target);
        running.kill().ok();
        running.wait().ok();
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"ban moi");
        // Lần sau dọn được file cũ.
        cleanup_old_exe(&dir);
        assert!(!dir.join("cua.old.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
