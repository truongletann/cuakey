//! Tiện ích dùng chung độc lập hệ điều hành: ngày UTC, đọc/ghi cấu hình, hồ sơ học, phiên bản.

use std::collections::HashMap;
use std::path::Path;

/// Đổi số giây Unix (UTC) thành chuỗi ngày `YYYY-MM-DD`.
pub fn ymd_from_unix_secs(secs: u64) -> String {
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

/// Ngày hiện tại dạng `YYYY-MM-DD` (UTC, không cần thêm crate ngoài).
pub fn today_ymd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    ymd_from_unix_secs(secs)
}

/// Phiên bản đang chạy. Bản debug cho phép giả lập bản cũ (`CUA_TEST_VERSION`) để thử cập nhật.
pub fn current_version() -> String {
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var("CUA_TEST_VERSION")
    {
        return v;
    }
    env!("CARGO_PKG_VERSION").to_string()
}

/// Chỉ bản debug: `CUA_TEST_INJECTED=1` cho hook xử lý cả phím giả lập (để script test
/// gõ tự động), dùng khóa riêng nên chạy song song được với bản đang dùng.
pub fn test_mode() -> bool {
    cfg!(debug_assertions) && std::env::var_os("CUA_TEST_INJECTED").is_some()
}

/// Đọc `config.toml` trong `dir`; chưa có file thì trả về cấu hình mặc định.
pub fn load_config(dir: &Path) -> Result<cua_core::Config, String> {
    let path = dir.join("config.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => cua_core::Config::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(cua_core::Config::default()),
        Err(e) => Err(format!("không đọc được {}: {e}", path.display())),
    }
}

/// Lựa chọn Anh/Việt theo app đã lưu từ lần chạy trước. File hỏng thì bỏ qua (tự ghi lại sau).
pub fn load_saved_apps(dir: &Path) -> HashMap<String, bool> {
    std::fs::read_to_string(dir.join("apps.toml"))
        .ok()
        .and_then(|t| cua_core::Config::parse(&t).ok())
        .map(|c| c.apps)
        .unwrap_or_default()
}

/// Lưu lựa chọn Anh/Việt theo app ra `apps.toml` trong `dir` qua file tạm và đổi tên nguyên tử.
pub fn save_apps(dir: &Path, apps: &HashMap<String, bool>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("apps.toml");
    let tmp = dir.join("apps.toml.tmp");
    let text = cua_core::Config::write_apps(apps);
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    // Trên Windows rename đè file đang có có thể lỗi nếu file đích tồn tại; xóa rồi đổi tên.
    #[cfg(windows)]
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Lưu hồ sơ học cá nhân ra `learn.tsv` trong `dir` qua file tạm và đổi tên nguyên tử.
pub fn save_learning(dir: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("learn.tsv");
    let tmp = dir.join("learn.tsv.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    // Trên Windows rename đè file đang có có thể lỗi nếu file đích tồn tại; xóa rồi đổi tên.
    #[cfg(windows)]
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Xử lý lệnh CLI `cua learn [--clear]` trên file `path`.
pub fn learn_cmd(path: &Path, clear: bool) -> Result<(), String> {
    if clear {
        match std::fs::remove_file(path) {
            Ok(()) => println!("Đã xóa hồ sơ học: {}", path.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                println!("Chưa có hồ sơ học ({})", path.display());
            }
            Err(e) => return Err(format!("không xóa được {}: {e}", path.display())),
        }
        return Ok(());
    }
    match std::fs::read_to_string(path) {
        Ok(text) => {
            println!("Hồ sơ học ({}):\n{text}", path.display());
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("Chưa có hồ sơ học ({}).", path.display());
            Ok(())
        }
        Err(e) => Err(format!("không đọc được {}: {e}", path.display())),
    }
}

/// Thoát chuỗi để nhúng an toàn vào literal `"..."` của AppleScript (`osascript`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn escape_applescript(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str(r#"\""#),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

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
        assert_eq!(
            load_saved_apps(&dir).get("com.apple.terminal"),
            Some(&false)
        );
        save_learning(&dir, "v1\tthí\tthis\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("learn.tsv")).unwrap(),
            "v1\tthí\tthis\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn escape_chuoi_applescript() {
        assert_eq!(
            escape_applescript("lỗi \"abc\" \\path\ndòng 2\r"),
            r#"lỗi \"abc\" \\path dòng 2 "#
        );
    }

    #[test]
    fn doc_cau_hinh_va_lenh_learn() {
        let dir = std::env::temp_dir().join(format!("cua-common-learn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), "[macros]\n\"@@\" = \"a@b.c\"\n").unwrap();
        let cfg = load_config(&dir).unwrap();
        assert_eq!(cfg.macros.get("@@").map(String::as_str), Some("a@b.c"));

        let learn_path = dir.join("learn.tsv");
        assert!(learn_cmd(&learn_path, false).is_ok());
        assert!(learn_cmd(&learn_path, true).is_ok());
        save_learning(&dir, "v1\ta\tb\n").unwrap();
        assert!(learn_cmd(&learn_path, false).is_ok());
        assert!(learn_cmd(&learn_path, true).is_ok());
        assert!(!learn_path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
