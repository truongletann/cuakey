//! Nội dung đăng ký khởi động cùng Windows (Task Scheduler) — logic thuần.

/// Tên task trong Task Scheduler.
#[cfg_attr(not(windows), allow(dead_code))]
pub const TASK_NAME: &str = "cua";

#[cfg_attr(not(windows), allow(dead_code))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
}
