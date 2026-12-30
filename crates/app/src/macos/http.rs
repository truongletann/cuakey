//! HTTPS GET tối giản trên macOS bằng `/usr/bin/curl` (dùng TLS & proxy của hệ điều hành,
//! không kéo thêm crate TLS vào binary).

use std::fs::{DirBuilder, OpenOptions};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Giới hạn kích thước phản hồi (8 MB): chặn file lạ quá lớn.
const MAX_BODY: usize = 8 * 1024 * 1024;
const USER_AGENT: &str = concat!("cua/", env!("CARGO_PKG_VERSION"));

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Response {
    pub status: u32,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// Thư mục tạm quyền `0o700` tự xóa cùng mọi file con khi ra khỏi phạm vi.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, String> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for _ in 0..64 {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("cua-http-{pid}-{nanos}-{seq}"));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("curl: không tạo được thư mục tạm: {e}")),
            }
        }
        Err("curl: không tạo được thư mục tạm duy nhất".into())
    }

    /// Tạo sẵn file trống quyền `0o600` (`O_CREAT | O_EXCL`) bên trong thư mục tạm `0o700`.
    fn create_file(&self, name: &str) -> Result<PathBuf, String> {
        let path = self.0.join(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("curl: không tạo được file tạm {name}: {e}"))?;
        Ok(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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
        "--proto-redir",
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

    let tmp_dir = TempDir::new()?;
    let hdr_file = tmp_dir.create_file("hdr")?;
    let body_file = tmp_dir.create_file("body")?;
    let max_filesize = MAX_BODY.to_string();
    cmd.args(["-L", "--max-filesize", &max_filesize, "-D"])
        .arg(&hdr_file)
        .arg("-o")
        .arg(&body_file)
        .args(["--", &url]);

    let out = cmd
        .output()
        .map_err(|e| format!("không chạy được /usr/bin/curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("không tải được từ {host}: {err}"));
    }

    let hdr_bytes = std::fs::read(&hdr_file)
        .map_err(|e| format!("curl: không đọc được header từ {host}: {e}"))?;
    let headers = String::from_utf8_lossy(&hdr_bytes);
    let (status, location) = crate::update::parse_curl_headers(&headers);
    if status == 0 {
        return Err(format!("curl: không đọc được mã trạng thái từ {host}"));
    }

    let body = match std::fs::metadata(&body_file) {
        Ok(meta) if meta.len() > MAX_BODY as u64 => {
            return Err("phản hồi quá lớn".into());
        }
        Ok(_) => {
            let data = std::fs::read(&body_file)
                .map_err(|e| format!("curl: không đọc được nội dung từ {host}: {e}"))?;
            if data.len() > MAX_BODY {
                return Err("phản hồi quá lớn".into());
            }
            data
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("curl: không đọc được nội dung từ {host}: {e}")),
    };

    Ok(Response {
        status,
        location,
        body,
    })
}
