//! Nhớ chế độ Anh/Việt theo ứng dụng đang focus — logic thuần.

use std::collections::HashMap;

/// Ứng dụng mặc định gõ tiếng Anh (terminal, IDE). Tên file thực thi (Windows) hoặc
/// Bundle ID (macOS), chữ thường.
const ENGLISH_BY_DEFAULT: &[&str] = &[
    // Windows
    "code.exe",
    "code - insiders.exe",
    "cursor.exe",
    "windsurf.exe",
    "zed.exe",
    "sublime_text.exe",
    "devenv.exe",
    "idea64.exe",
    "pycharm64.exe",
    "goland64.exe",
    "webstorm64.exe",
    "clion64.exe",
    "rider64.exe",
    "rustrover64.exe",
    "windowsterminal.exe",
    "wt.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "mintty.exe",
    // macOS
    "com.microsoft.vscode",
    "com.microsoft.vscodeinsiders",
    "com.todesktop.230313mzl4w4u92",
    "com.exafunction.windsurf",
    "dev.zed.zed",
    "com.sublimetext.3",
    "com.sublimetext.4",
    "com.apple.dt.xcode",
    "com.jetbrains.intellij",
    "com.jetbrains.intellij.ce",
    "com.jetbrains.pycharm",
    "com.jetbrains.pycharm.ce",
    "com.jetbrains.goland",
    "com.jetbrains.webstorm",
    "com.jetbrains.clion",
    "com.jetbrains.rider",
    "com.jetbrains.rustrover",
    "com.jetbrains.datagrip",
    "com.jetbrains.phpstorm",
    "com.apple.terminal",
    "com.googlecode.iterm2",
    "dev.warp.warp-stable",
    "com.mitchellh.ghostty",
    "org.alacritty",
    "com.github.wez.wezterm",
    "net.kovidgoyal.kitty",
    "co.zeit.hyper",
];

/// App có ô gợi ý tự hoàn thành bôi đen chữ (thanh địa chỉ trình duyệt, Excel): cần gõ ký tự
/// giả trước khi xóa. App khác không cần — ký tự giả còn có thể bị chặn (ô `maxlength` đầy)
/// làm Backspace thừa xóa mất 1 chữ.
const AUTOCOMPLETE_APPS: &[&str] = &[
    // Windows
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "firefox.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "excel.exe",
    // macOS
    "com.google.chrome",
    "com.google.chrome.canary",
    "com.apple.safari",
    "com.microsoft.edgemac",
    "com.brave.browser",
    "org.mozilla.firefox",
    "com.operasoftware.opera",
    "com.vivaldi.vivaldi",
    "company.thebrowser.browser",
    "app.zen-browser.zen",
    "com.microsoft.excel",
];

/// Danh sách app AppKit native trên macOS đã xác minh đọc/sửa an toàn vùng UTF-16 qua
/// Accessibility API (dùng cho `Esc` sau Space theo `VerifiedRange`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const VERIFIED_RANGE_APPS: &[&str] = &["com.apple.textedit", "com.apple.notes", "com.apple.mail"];

pub fn needs_autocomplete_breaker(app: &str) -> bool {
    AUTOCOMPLETE_APPS.contains(&app.to_lowercase().as_str())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_verified_range_app(app: &str) -> bool {
    VERIFIED_RANGE_APPS.contains(&app.to_lowercase().as_str())
}

#[derive(Default, Debug)]
pub struct AppModes {
    /// Chế độ người dùng đã chọn cho từng app trong phiên này.
    remembered: HashMap<String, bool>,
    /// Mặc định do người dùng cấu hình (mục [apps] trong config).
    configured: HashMap<String, bool>,
}

impl AppModes {
    pub fn new(configured: HashMap<String, bool>) -> Self {
        let configured = configured
            .into_iter()
            .map(|(k, v)| (k.to_lowercase(), v))
            .collect();
        AppModes {
            remembered: HashMap::new(),
            configured,
        }
    }

    /// true = tiếng Việt.
    pub fn mode_for(&self, app: &str) -> bool {
        let app = app.to_lowercase();
        if let Some(&v) = self
            .remembered
            .get(&app)
            .or_else(|| self.configured.get(&app))
        {
            return v;
        }
        !ENGLISH_BY_DEFAULT.contains(&app.as_str())
    }

    /// Nạp lựa chọn đã lưu từ lần chạy trước (ưu tiên hơn cấu hình).
    pub fn load_saved(&mut self, saved: HashMap<String, bool>) {
        self.remembered
            .extend(saved.into_iter().map(|(k, v)| (k.to_lowercase(), v)));
    }

    /// Ghi nhớ lựa chọn. Trả về true nếu có thay đổi (cần lưu xuống file).
    pub fn remember(&mut self, app: &str, vietnamese: bool) -> bool {
        self.remembered.insert(app.to_lowercase(), vietnamese) != Some(vietnamese)
    }

    pub fn remembered(&self) -> &HashMap<String, bool> {
        &self.remembered
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ky_tu_gia_chi_cho_trinh_duyet_va_excel() {
        assert!(needs_autocomplete_breaker("Chrome.exe"));
        assert!(needs_autocomplete_breaker("EXCEL.EXE"));
        assert!(!needs_autocomplete_breaker("code.exe"));
        assert!(!needs_autocomplete_breaker("windowsterminal.exe"));
    }

    #[test]
    fn mac_dinh_theo_loai_app() {
        let m = AppModes::default();
        assert!(!m.mode_for("Code.exe"));
        assert!(!m.mode_for("WindowsTerminal.exe"));
        assert!(m.mode_for("chrome.exe"));
        assert!(m.mode_for("Zalo.exe"));
    }

    #[test]
    fn nho_lua_chon_cua_nguoi_dung() {
        let mut m = AppModes::default();
        m.remember("code.exe", true);
        assert!(m.mode_for("Code.exe"));
        m.remember("chrome.exe", false);
        assert!(!m.mode_for("chrome.exe"));
    }

    #[test]
    fn lua_chon_da_luu_uu_tien_hon_cau_hinh() {
        let saved = HashMap::from([("code.exe".to_string(), false)]);
        let mut m = AppModes::new(HashMap::from([("code.exe".to_string(), true)]));
        m.load_saved(saved);
        assert!(!m.mode_for("code.exe"));
    }

    #[test]
    fn remember_bao_khi_co_thay_doi() {
        let mut m = AppModes::default();
        assert!(m.remember("chrome.exe", false));
        assert!(!m.remember("chrome.exe", false));
        assert_eq!(m.remembered().get("chrome.exe"), Some(&false));
    }

    #[test]
    fn cau_hinh_ghi_de_mac_dinh() {
        let m = AppModes::new(HashMap::from([("Code.exe".to_string(), true)]));
        assert!(m.mode_for("code.exe"));
    }

    #[test]
    fn macos_bundle_id_mac_dinh_va_breaker() {
        let m = AppModes::default();
        assert!(!m.mode_for("com.microsoft.VSCode"));
        assert!(!m.mode_for("com.apple.Terminal"));
        assert!(!m.mode_for("com.googlecode.iterm2"));
        assert!(!m.mode_for("com.apple.dt.Xcode"));
        assert!(m.mode_for("com.google.Chrome"));
        assert!(m.mode_for("com.apple.TextEdit"));

        assert!(needs_autocomplete_breaker("com.apple.Safari"));
        assert!(needs_autocomplete_breaker("company.thebrowser.Browser"));
        assert!(!needs_autocomplete_breaker("com.apple.spotlight"));

        assert!(is_verified_range_app("com.apple.TextEdit"));
        assert!(is_verified_range_app("com.apple.Notes"));
        assert!(is_verified_range_app("com.apple.mail"));
        assert!(!is_verified_range_app("com.google.Chrome"));
    }
}
