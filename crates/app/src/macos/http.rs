//! HTTPS GET tối giản trên macOS bằng `/usr/bin/curl` (dùng TLS & proxy của hệ điều hành,
//! không kéo thêm crate TLS vào binary).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// Giới hạn kích thước phản hồi (8 MB): chặn file lạ quá lớn.
const MAX_BODY: usize = 8 * 1024 * 1024;
const USER_AGENT: &str = concat!("cua/", env!("CARGO_PKG_VERSION"));

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Response {
    pub status: u32,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// File tạm tự xóa khi ra khỏi phạm vi.
struct TempFile(PathBuf);

impl TempFile {
    fn new(kind: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let name = format!("cua-http-{}-{}-{kind}.tmp", std::process::id(), seq);
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// GET `https://{host}{path}`.
/// `follow`: tự đi theo chuyển hướng để tải file (giới hạn 8 MB); tắt để đọc header `Location`
/// của `releases/latest`.
pub fn get(host: &str, path: &str, follow: bool) -> Result<Response, String> {
    let url = format!("https://{host}{path}");
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-sS",
        "--proto",
        "=https",
        "--tlsv1.2",
        "--connect-timeout",
        "10",
        "--max-time",
        "30",
        "-A",
        USER_AGENT,
    ]);

    if !follow {
        cmd.args(["-D", "-", "-o", "/dev/null", "--", &url]);
        let out = cmd
            .output()
            .map_err(|e| format!("không chạy được /usr/bin/curl: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("không kết nối được {host}: {err}"));
        }
        let headers = String::from_utf8_lossy(&out.stdout);
        let (status, location) = crate::update::parse_curl_headers(&headers);
        if status == 0 {
            return Err(format!("curl: không đọc được mã trạng thái từ {host}"));
        }
        return Ok(Response {
            status,
            location,
            body: Vec::new(),
        });
    }

    let hdr_file = TempFile::new("hdr");
    let body_file = TempFile::new("body");
    cmd.args(["-L", "--max-filesize", "8388608", "-D"])
        .arg(&hdr_file.0)
        .arg("-o")
        .arg(&body_file.0)
        .args(["--", &url]);

    let out = cmd
        .output()
        .map_err(|e| format!("không chạy được /usr/bin/curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("không tải được từ {host}: {err}"));
    }

    let hdr_bytes = std::fs::read(&hdr_file.0)
        .map_err(|e| format!("curl: không đọc được header từ {host}: {e}"))?;
    let headers = String::from_utf8_lossy(&hdr_bytes);
    let (status, location) = crate::update::parse_curl_headers(&headers);
    if status == 0 {
        return Err(format!("curl: không đọc được mã trạng thái từ {host}"));
    }

    let body = match std::fs::metadata(&body_file.0) {
        Ok(meta) if meta.len() > MAX_BODY as u64 => {
            return Err("phản hồi quá lớn".into());
        }
        Ok(_) => {
            let data = std::fs::read(&body_file.0)
                .map_err(|e| format!("curl: không đọc được nội dung từ {host}: {e}"))?;
            if data.len() > MAX_BODY {
                return Err("phản hồi quá lớn".into());
            }
            data
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("curl: không đọc được nội dung từ {host}: {e}")),
    };

    Ok(Response {
        status,
        location,
        body,
    })
}
