//! Bảng từ điển nhị phân tĩnh cho Level 2 (Layout v1, little-endian, không padding).
//! Đọc trực tiếp từ `&[u8]` (`include_bytes!`) bằng slice kiểm tra biên + `from_le_bytes`,
//! không ép kiểu con trỏ, không panic nếu dữ liệu lỗi (fallback về chế độ rỗng).

#![allow(dead_code)]

use std::cmp::Ordering;

pub(crate) const MAGIC: [u8; 4] = *b"CUAK";
pub(crate) const VERSION: u16 = 1;
pub(crate) const HEADER_LEN: u16 = 32;
/// Phiên bản bộ luật Telex (sau khi đã tắt `late_d`, `late_hat`, `late_w`, `standalone_w`).
pub(crate) const RULES_REV: u32 = 1;

pub(crate) const CTX_NONE: u16 = 0;
pub(crate) const CTX_UNK: u16 = 1;
pub(crate) const CTX_NUM: u16 = 2;
pub(crate) const CTX_VOCAB_START: u16 = 16;

pub(crate) const FLAG_CLASS_MASK: u8 = 0x03;
pub(crate) const FLAG_NEUTRAL: u8 = 0;
pub(crate) const FLAG_VI: u8 = 1;
pub(crate) const FLAG_EN: u8 = 2;
pub(crate) const FLAG_AMBIGUOUS: u8 = 3;
pub(crate) const FLAG_GENERIC_LEFT: u8 = 0x04;

pub(crate) const HINT_PREFER_RAW: u8 = 3;
pub(crate) const HINT_CONTEXT_DEFER: u8 = 5;

/// Blob tĩnh nhúng vào binary.
pub(crate) static STATIC_BLOB: &[u8] = include_bytes!("../data/lexicon_v1.bin");

/// Đóng gói chuỗi ASCII 1–12 chữ cái thành `u64` (5 bit/ký tự, a=1..=z=26, gấp chữ hoa).
/// Chuỗi rỗng, dài hơn 12 ký tự hoặc chứa ký tự ngoài `a..=z`/`A..=Z` trả về `None` (không cắt cụt).
pub(crate) fn pack_ascii(s: &str) -> Option<u64> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 12 {
        return None;
    }
    let mut acc: u64 = 0;
    for &b in bytes {
        let lower = b.to_ascii_lowercase();
        if !lower.is_ascii_lowercase() {
            return None;
        }
        let val = u64::from(lower - b'a' + 1);
        acc = (acc << 5) | val;
    }
    Some(acc)
}

#[inline]
fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn i16_le(b: &[u8], off: usize) -> i16 {
    i16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn u64_le(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LexiconHeader {
    pub version: u16,
    pub header_len: u16,
    pub total_bytes: u32,
    pub rules_rev: u32,
    pub v_count: u16,
    pub k_count: u16,
    pub h_count: u16,
    pub b_count: u16,
    pub t_count: u16,
    pub pool_len: u16,
}

impl LexiconHeader {
    pub(crate) fn parse(blob: &[u8]) -> Option<Self> {
        if blob.len() < HEADER_LEN as usize || blob[0..4] != MAGIC {
            return None;
        }
        let version = u16_le(blob, 4);
        let header_len = u16_le(blob, 6);
        let total_bytes = u32_le(blob, 8);
        if version != VERSION || header_len != HEADER_LEN || total_bytes as usize != blob.len() {
            return None;
        }
        let hdr = Self {
            version,
            header_len,
            total_bytes,
            rules_rev: u32_le(blob, 12),
            v_count: u16_le(blob, 16),
            k_count: u16_le(blob, 18),
            h_count: u16_le(blob, 20),
            b_count: u16_le(blob, 22),
            t_count: u16_le(blob, 24),
            pool_len: u16_le(blob, 26),
        };
        let expected = HEADER_LEN as usize
            + 3 * hdr.v_count as usize
            + 10 * hdr.k_count as usize
            + 11 * hdr.h_count as usize
            + 6 * hdr.b_count as usize
            + 8 * hdr.t_count as usize
            + hdr.pool_len as usize;
        (expected == blob.len()).then_some(hdr)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VocabEntry {
    pub id: u16,
    pub flags: u8,
}

impl VocabEntry {
    pub(crate) fn class_bits(self) -> u8 {
        self.flags & FLAG_CLASS_MASK
    }

    pub(crate) fn is_generic_left(self) -> bool {
        self.flags & FLAG_GENERIC_LEFT != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CollisionEntry {
    /// 1-based collision ID (`index + 1`).
    pub id: u16,
    pub prior: i16,
}

/// Bộ tra cứu từ điển nhị phân không cấp phát bộ nhớ động.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lexicon<'a> {
    v_sec: &'a [u8],
    k_sec: &'a [u8],
    h_sec: &'a [u8],
    b_sec: &'a [u8],
    t_sec: &'a [u8],
    pool: &'a [u8],
    v_count: usize,
    k_count: usize,
    h_count: usize,
    b_count: usize,
    t_count: usize,
}

impl<'a> Lexicon<'a> {
    /// Tải từ điển tĩnh nhúng sẵn; nếu blob lỗi trả về `None` để fallback an toàn.
    pub(crate) fn builtin() -> Option<Lexicon<'static>> {
        Lexicon::from_bytes(STATIC_BLOB)
    }

    /// Kiểm tra toàn vẹn header + rules_rev + giới hạn slice (nhanh, không panic).
    pub(crate) fn from_bytes(blob: &'a [u8]) -> Option<Self> {
        let hdr = LexiconHeader::parse(blob)?;
        if hdr.rules_rev != RULES_REV {
            return None;
        }
        let v_count = hdr.v_count as usize;
        let k_count = hdr.k_count as usize;
        let h_count = hdr.h_count as usize;
        let b_count = hdr.b_count as usize;
        let t_count = hdr.t_count as usize;
        let pool_len = hdr.pool_len as usize;

        let v_start = HEADER_LEN as usize;
        let k_start = v_start + 3 * v_count;
        let h_start = k_start + 10 * k_count;
        let b_start = h_start + 11 * h_count;
        let t_start = b_start + 6 * b_count;
        let p_start = t_start + 8 * t_count;
        if p_start + pool_len != blob.len() {
            return None;
        }

        Some(Self {
            v_sec: &blob[v_start..k_start],
            k_sec: &blob[k_start..h_start],
            h_sec: &blob[h_start..b_start],
            b_sec: &blob[b_start..t_start],
            t_sec: &blob[t_start..p_start],
            pool: &blob[p_start..],
            v_count,
            k_count,
            h_count,
            b_count,
            t_count,
        })
    }

    /// Kiểm tra sâu toàn bộ offset, UTF-8 và thứ tự sắp xếp (dùng trong unit test & generator).
    #[cfg(test)]
    pub(crate) fn validate_deep(&self) -> Result<(), String> {
        let mut prev_off = 0usize;
        let mut prev_word: Option<&str> = None;
        for i in 0..self.v_count {
            let off = u16_le(self.v_sec, i * 3) as usize;
            let end = if i + 1 < self.v_count {
                u16_le(self.v_sec, (i + 1) * 3) as usize
            } else {
                self.pool.len()
            };
            if off < prev_off || off > end || end > self.pool.len() {
                return Err(format!("V[{i}] offset lỗi: {off}..{end}"));
            }
            let s = std::str::from_utf8(&self.pool[off..end])
                .map_err(|e| format!("V[{i}] UTF-8 lỗi: {e}"))?;
            if let Some(p) = prev_word
                && p >= s
            {
                return Err(format!("V không tăng nghiêm ngặt: {p:?} >= {s:?}"));
            }
            prev_word = Some(s);
            prev_off = off;
        }

        let mut prev_k: Option<u64> = None;
        for i in 0..self.k_count {
            let k = u64_le(self.k_sec, i * 10);
            if let Some(p) = prev_k
                && p >= k
            {
                return Err(format!("K không tăng nghiêm ngặt tại {i}"));
            }
            prev_k = Some(k);
        }

        let mut prev_h: Option<(u64, u16)> = None;
        for i in 0..self.h_count {
            let key = (u64_le(self.h_sec, i * 11), u16_le(self.h_sec, i * 11 + 8));
            if let Some(p) = prev_h
                && p >= key
            {
                return Err(format!("H không tăng nghiêm ngặt tại {i}"));
            }
            prev_h = Some(key);
        }

        let mut prev_b: Option<(u16, u16)> = None;
        for i in 0..self.b_count {
            let key = (u16_le(self.b_sec, i * 6), u16_le(self.b_sec, i * 6 + 2));
            if let Some(p) = prev_b
                && p >= key
            {
                return Err(format!("B không tăng nghiêm ngặt tại {i}"));
            }
            prev_b = Some(key);
        }

        let mut prev_t: Option<(u16, u16, u16)> = None;
        for i in 0..self.t_count {
            let key = (
                u16_le(self.t_sec, i * 8),
                u16_le(self.t_sec, i * 8 + 2),
                u16_le(self.t_sec, i * 8 + 4),
            );
            if let Some(p) = prev_t
                && p >= key
            {
                return Err(format!("T không tăng nghiêm ngặt tại {i}"));
            }
            prev_t = Some(key);
        }
        Ok(())
    }

    #[inline]
    fn vocab_bytes(&self, idx: usize) -> &'a [u8] {
        let start = u16_le(self.v_sec, idx * 3) as usize;
        let end = if idx + 1 < self.v_count {
            u16_le(self.v_sec, (idx + 1) * 3) as usize
        } else {
            self.pool.len()
        };
        if start <= end && end <= self.pool.len() {
            &self.pool[start..end]
        } else {
            &[]
        }
    }

    /// Tra cứu từ chữ thường NFC trong bảng `V`.
    pub(crate) fn lookup_vocab(&self, lower_nfc: &str) -> Option<VocabEntry> {
        let target = lower_nfc.as_bytes();
        let mut lo = 0usize;
        let mut hi = self.v_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.vocab_bytes(mid).cmp(target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let id = CTX_VOCAB_START.checked_add(mid as u16)?;
                    let flags = self.v_sec[mid * 3 + 2];
                    return Some(VocabEntry { id, flags });
                }
            }
        }
        None
    }

    /// Lấy chuỗi UTF-8 theo vocab ID (`>= CTX_VOCAB_START`), dùng khi ghi TSV ở P4.
    pub(crate) fn vocab_word(&self, id: u16) -> Option<&'a str> {
        let idx = usize::from(id.checked_sub(CTX_VOCAB_START)?);
        if idx >= self.v_count {
            return None;
        }
        std::str::from_utf8(self.vocab_bytes(idx)).ok()
    }

    /// Tra cứu `raw` ASCII trong bảng `K` (collision).
    pub(crate) fn lookup_collision(&self, raw: &str) -> Option<CollisionEntry> {
        let packed = pack_ascii(raw)?;
        let mut lo = 0usize;
        let mut hi = self.k_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let cur = u64_le(self.k_sec, mid * 10);
            match cur.cmp(&packed) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    let prior = i16_le(self.k_sec, mid * 10 + 8);
                    return Some(CollisionEntry {
                        id: (mid + 1) as u16,
                        prior,
                    });
                }
            }
        }
        None
    }

    /// Tra cứu gợi ý prefix trong bảng `H`: ưu tiên khóa cụ thể `(prefix, prev1)`, rồi `(prefix, 0)`.
    pub(crate) fn lookup_prefix_hint(&self, prefix: &str, prev1: u16) -> Option<u8> {
        let packed = pack_ascii(prefix)?;
        if prev1 != CTX_NONE
            && let Some(h) = self.find_prefix_exact(packed, prev1)
        {
            return Some(h);
        }
        self.find_prefix_exact(packed, CTX_NONE)
    }

    fn find_prefix_exact(&self, packed: u64, prev1: u16) -> Option<u8> {
        let target = (packed, prev1);
        let mut lo = 0usize;
        let mut hi = self.h_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let off = mid * 11;
            let cur = (u64_le(self.h_sec, off), u16_le(self.h_sec, off + 8));
            match cur.cmp(&target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(self.h_sec[off + 10]),
            }
        }
        None
    }

    /// Tra cứu bigram chính xác trong bảng `B`.
    pub(crate) fn lookup_bigram(&self, prev1: u16, collision_id: u16) -> Option<i16> {
        let target = (prev1, collision_id);
        let mut lo = 0usize;
        let mut hi = self.b_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let off = mid * 6;
            let cur = (u16_le(self.b_sec, off), u16_le(self.b_sec, off + 2));
            match cur.cmp(&target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(i16_le(self.b_sec, off + 4)),
            }
        }
        None
    }

    /// Tra cứu trigram chính xác trong bảng `T`.
    pub(crate) fn lookup_trigram(&self, prev2: u16, prev1: u16, collision_id: u16) -> Option<i16> {
        let target = (prev2, prev1, collision_id);
        let mut lo = 0usize;
        let mut hi = self.t_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let off = mid * 8;
            let cur = (
                u16_le(self.t_sec, off),
                u16_le(self.t_sec, off + 2),
                u16_le(self.t_sec, off + 4),
            );
            match cur.cmp(&target) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(i16_le(self.t_sec, off + 6)),
            }
        }
        None
    }

    /// Kiểm tra một vocab ID có thuộc tập `GenericLeft` không (bao gồm `CTX_NUM`).
    pub(crate) fn is_generic_left(&self, id: u16) -> bool {
        if id == CTX_NUM {
            return true;
        }
        let Some(idx) = id.checked_sub(CTX_VOCAB_START).map(usize::from) else {
            return false;
        };
        idx < self.v_count && (self.v_sec[idx * 3 + 2] & FLAG_GENERIC_LEFT != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_ascii_chuan_va_khong_cat_cut() {
        assert_eq!(pack_ascii(""), None);
        assert_eq!(pack_ascii("a"), Some(1));
        assert_eq!(pack_ascii("Z"), Some(26));
        assert_eq!(pack_ascii("as"), pack_ascii("AS"));
        assert_eq!(pack_ascii("Rust"), pack_ascii("rust"));
        assert_eq!(pack_ascii("a1"), None);
        assert_eq!(pack_ascii("á"), None);
        assert!(pack_ascii("abcdefghijkl").is_some());
        assert_eq!(pack_ascii("abcdefghijklm"), None);
        assert_ne!(pack_ascii("a"), pack_ascii("aa"));
    }

    #[test]
    fn header_loi_tra_none_khong_panic() {
        assert_eq!(LexiconHeader::parse(&[]), None);
        assert_eq!(LexiconHeader::parse(&[0u8; 32]), None);
        assert!(Lexicon::from_bytes(&[]).is_none());
        let mut bad_rev = [0u8; 32];
        bad_rev[0..4].copy_from_slice(&MAGIC);
        bad_rev[4..6].copy_from_slice(&VERSION.to_le_bytes());
        bad_rev[6..8].copy_from_slice(&HEADER_LEN.to_le_bytes());
        bad_rev[8..12].copy_from_slice(&32u32.to_le_bytes());
        bad_rev[12..16].copy_from_slice(&999u32.to_le_bytes());
        assert!(Lexicon::from_bytes(&bad_rev).is_none());
    }

    #[test]
    fn static_blob_hop_le_va_toan_ven() {
        let lex = Lexicon::builtin().expect("STATIC_BLOB phải hợp lệ");
        lex.validate_deep().expect("STATIC_BLOB phải toàn vẹn sâu");
    }
}
