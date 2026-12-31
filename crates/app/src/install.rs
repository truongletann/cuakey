//! Nội dung đăng ký khởi động cùng hệ điều hành (Windows Task Scheduler, macOS LaunchAgent /
//! Info.plist / ICNS) — logic thuần.

/// Tên task trong Task Scheduler.
#[cfg_attr(not(windows), allow(dead_code))]
pub const TASK_NAME: &str = "cua";

/// Nhãn LaunchAgent và Bundle Identifier trên macOS.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const LAUNCH_AGENT_LABEL: &str = "com.truongletann.cuakey";

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// XML task: chạy `exe` khi `user` đăng nhập, quyền cao nhất (gõ được trong app chạy Admin),
/// không dừng khi chạy pin, không giới hạn thời gian chạy.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn task_xml(exe: &str, user: &str) -> String {
    let exe = xml_escape(exe);
    let user = xml_escape(user);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>cua - bộ gõ Telex</Description></RegistrationInfo>
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{exe}</Command></Exec>
  </Actions>
</Task>
"#
    )
}

#[cfg_attr(not(windows), allow(dead_code))]
fn same_dir(a: &str, b: &str) -> bool {
    a.trim()
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim().trim_end_matches('\\'))
}

/// PATH sau khi thêm `dir` (None nếu đã có sẵn, không cần ghi lại).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn path_with(path: &str, dir: &str) -> Option<String> {
    if path.split(';').any(|p| same_dir(p, dir)) {
        return None;
    }
    let base = path.trim_end_matches(';');
    Some(if base.is_empty() {
        dir.to_string()
    } else {
        format!("{base};{dir}")
    })
}

/// PATH sau khi bỏ `dir` (None nếu vốn không có).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn path_without(path: &str, dir: &str) -> Option<String> {
    let parts: Vec<&str> = path.split(';').collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !same_dir(p, dir))
        .collect();
    (kept.len() != parts.len()).then(|| kept.join(";"))
}

/// File LaunchAgent plist chạy `exe` khi đăng nhập macOS (`KeepAlive` chỉ khi thoát bất thường).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn launch_agent_plist(exe: &str) -> String {
    let exe = xml_escape(exe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LAUNCH_AGENT_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key><false/>
  </dict>
  <key>ProcessType</key><string>Interactive</string>
  <key>AbandonProcessGroup</key><true/>
</dict>
</plist>
"#
    )
}

/// File `Info.plist` cho bundle `~/Applications/CuaKey.app`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn info_plist(version: &str) -> String {
    let version = xml_escape(version);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>{LAUNCH_AGENT_LABEL}</string>
  <key>CFBundleName</key><string>CuaKey</string>
  <key>CFBundleDisplayName</key><string>CuaKey</string>
  <key>CFBundleExecutable</key><string>cua</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>{version}</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#
    )
}

/// Đóng gói ảnh PNG (256×256) vào container `.icns` (`ic08`) cho icon `.app` macOS.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn icns_from_png(png: &[u8]) -> Vec<u8> {
    let icon_len = u32::try_from(png.len())
        .ok()
        .and_then(|n| n.checked_add(8))
        .expect("PNG quá lớn cho định dạng ICNS");
    let total_len = icon_len
        .checked_add(8)
        .expect("PNG quá lớn cho định dạng ICNS");
    let mut out = Vec::with_capacity(16 + png.len());
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&total_len.to_be_bytes());
    out.extend_from_slice(b"ic08");
    out.extend_from_slice(&icon_len.to_be_bytes());
    out.extend_from_slice(png);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn them_bot_thu_muc_trong_path() {
        let dir = r"C:\Users\a\AppData\Local\Programs\cua";
        assert_eq!(path_with("", dir).as_deref(), Some(dir));
        assert_eq!(path_with(r"C:\bin;", dir), Some(format!(r"C:\bin;{dir}")));
        // Đã có (khác hoa thường / có dấu \ cuối) thì không thêm lần nữa.
        let upper = format!(r"C:\bin;{}\", dir.to_uppercase());
        assert_eq!(path_with(&upper, dir), None);
        let full = format!(r"C:\bin;{dir};D:\x");
        assert_eq!(path_without(&full, dir).as_deref(), Some(r"C:\bin;D:\x"));
        assert_eq!(path_without(r"C:\bin", dir), None);
    }

    #[test]
    fn xml_co_du_cau_hinh_quan_trong() {
        let x = task_xml(r"C:\Users\A&B\cua.exe", r"PC\a&b");
        assert!(x.contains(r"<Command>C:\Users\A&amp;B\cua.exe</Command>"));
        assert!(x.contains(r"<UserId>PC\a&amp;b</UserId>"));
        assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(x.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }

    #[test]
    fn macos_plist_escape_va_keepalive() {
        let plist =
            launch_agent_plist("/Users/a&b/<c>\"'d/Applications/CuaKey.app/Contents/MacOS/cua");
        assert!(plist.contains("&amp;"));
        assert!(plist.contains("&lt;c&gt;"));
        assert!(plist.contains("&quot;"));
        assert!(plist.contains("&apos;"));
        assert!(plist.contains("<key>Label</key><string>com.truongletann.cuakey</string>"));
        assert!(plist.contains("<key>RunAtLoad</key><true/>"));
        assert!(plist.contains("<key>SuccessfulExit</key><false/>"));
        assert!(plist.contains("<key>ProcessType</key><string>Interactive</string>"));
        assert!(plist.contains("<key>AbandonProcessGroup</key><true/>"));

        let info = info_plist("0.2.2");
        assert!(info.contains("com.truongletann.cuakey"));
        assert!(info.contains("<key>CFBundleExecutable</key><string>cua</string>"));
        assert!(info.contains("<key>LSUIElement</key><true/>"));
        assert!(info.contains("<key>CFBundleIconFile</key><string>AppIcon</string>"));
        assert!(info.contains("0.2.2"));
    }

    #[test]
    fn macos_icns_tu_png() {
        let png = include_bytes!("../../../assets/logo.png");
        let icns = icns_from_png(png);
        assert_eq!(&icns[0..4], b"icns");
        assert_eq!(&icns[4..8], &(16 + png.len() as u32).to_be_bytes());
        assert_eq!(&icns[8..12], b"ic08");
        assert_eq!(&icns[12..16], &(8 + png.len() as u32).to_be_bytes());
        assert_eq!(&icns[16..], png);
    }
}
