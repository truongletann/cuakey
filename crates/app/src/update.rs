//! Logic thuần của `cua update`: so phiên bản, đọc tag từ chuyển hướng, kiểm chữ ký.
//! Phần tải mạng nằm ở `win/http.rs`, luồng cập nhật ở `win/setup.rs`.

use ed25519_compact::{PublicKey, Signature};

/// Repo phát hành trên GitHub.
pub const REPO: &str = "truongletann/cuakey";

/// Khóa công khai ed25519 của người phát hành (khóa bí mật giữ ngoài repo, xem
/// `cua-release keygen`). Chỉ bản `cua.exe` có chữ ký khớp khóa này mới được cài.
const PUBLIC_KEY: [u8; 32] = [
    0x0b, 0x74, 0x6b, 0xff, 0xff, 0x4d, 0x68, 0xf8, 0x6a, 0x64, 0x11, 0xc8, 0xd4, 0x76, 0x95, 0x68,
    0x60, 0xb6, 0xc5, 0x23, 0x0f, 0x59, 0x22, 0x64, 0x2a, 0x4c, 0xf9, 0x99, 0x8e, 0x2e, 0xdd, 0xe8,
];

/// "v0.1.4" hoặc "0.1.4" → (0, 1, 4).
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let mut it = s.split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

/// Bản `latest` mới hơn bản đang chạy không.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Tag phiên bản từ header Location của `.../releases/latest`
/// (vd. "https://github.com/x/y/releases/tag/v0.1.4" → "v0.1.4").
pub fn tag_from_location(location: &str) -> Option<&str> {
    let tag = location.trim().rsplit_once("/releases/tag/")?.1;
    parse_version(tag).map(|_| tag)
}

fn verify_with(key: &[u8; 32], data: &[u8], sig: &[u8]) -> bool {
    let (Ok(pk), Ok(sig)) = (PublicKey::from_slice(key), Signature::from_slice(sig)) else {
        return false;
    };
    pk.verify(data, &sig).is_ok()
}

/// File `cua.exe` tải về có đúng do người phát hành ký không.
pub fn verify(data: &[u8], sig: &[u8]) -> bool {
    verify_with(&PUBLIC_KEY, data, sig)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_compact::{KeyPair, Seed};

    #[test]
    fn so_sanh_phien_ban() {
        assert_eq!(parse_version("v0.1.4"), Some((0, 1, 4)));
        assert_eq!(parse_version("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_version("v0.1"), None);
        assert_eq!(parse_version("v0.1.4-beta"), None);
        assert!(is_newer("v0.1.10", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("v0.1.3", "0.1.3"));
        assert!(!is_newer("v0.1.2", "0.1.3"));
        assert!(!is_newer("rac", "0.1.3"));
    }

    #[test]
    fn doc_tag_tu_location() {
        let loc = "https://github.com/truongletann/cuakey/releases/tag/v0.2.0";
        assert_eq!(tag_from_location(loc), Some("v0.2.0"));
        assert_eq!(tag_from_location("https://github.com/x/y/releases"), None);
        assert_eq!(
            tag_from_location("https://github.com/x/y/releases/tag/rac"),
            None
        );
    }

    #[test]
    fn kiem_chu_ky() {
        let kp = KeyPair::from_seed(Seed::new([7u8; 32]));
        let mut key = [0u8; 32];
        key.copy_from_slice(kp.pk.as_ref());
        let data = b"cua.exe noi dung";
        let sig = kp.sk.sign(data, None);
        assert!(verify_with(&key, data, sig.as_ref()));
        // Sửa 1 byte nội dung, chữ ký sai, chữ ký cụt → đều từ chối.
        assert!(!verify_with(&key, b"cua.exe noi dunG", sig.as_ref()));
        let mut bad = sig.as_ref().to_vec();
        bad[0] ^= 1;
        assert!(!verify_with(&key, data, &bad));
        assert!(!verify_with(&key, data, &bad[..10]));
        // Khóa thật của cua không nhận chữ ký của khóa thử.
        assert!(!verify(data, sig.as_ref()));
    }
}
