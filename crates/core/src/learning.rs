//! Hồ sơ thứ tự dấu thanh (`ToneProfile`) và kho học cá nhân (`LearningStore`) với lưu trữ TSV.
//! Theo Spec 2.3 & 3.2:
//! - Chỉ học từ phản hồi `Esc` hai chiều (L1/L2) và âm tiết Việt rõ ràng (`ToneProfile`).
//! - File `%APPDATA%\cua\learn.tsv` (UTF-8, phân cách TAB, tối đa 64 KiB đầu vào).
//! - Không lưu lịch sử câu hay phím tự do ngoài bảng từ vựng `V` / `K`.

use std::collections::{BTreeMap, BTreeSet};

use crate::lexicon::{CTX_NONE, CTX_NUM, CTX_UNK, CTX_VOCAB_START, Lexicon};

/// Phụ âm cuối hợp lệ trong tiếng Việt dùng làm khóa của `ToneProfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Coda {
    C,
    Ch,
    M,
    N,
    Ng,
    Nh,
    P,
    T,
}

impl Coda {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "c" => Some(Self::C),
            "ch" => Some(Self::Ch),
            "m" => Some(Self::M),
            "n" => Some(Self::N),
            "ng" => Some(Self::Ng),
            "nh" => Some(Self::Nh),
            "p" => Some(Self::P),
            "t" => Some(Self::T),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Ch => "ch",
            Self::M => "m",
            Self::N => "n",
            Self::Ng => "ng",
            Self::Nh => "nh",
            Self::P => "p",
            Self::T => "t",
        }
    }
}

/// Vị trí phím dấu thanh so với phụ âm cuối.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TonePos {
    Before,
    Inside,
    After,
}

/// Khóa nhóm cho `ToneProfile`: `(phím dấu thanh, phụ âm cuối, có dấu phụ mũ/trăng/móc không)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ToneKey {
    pub tone_key: char,
    pub coda: Coda,
    pub shaped: bool,
}

/// Quan sát thứ tự dấu thanh thu được từ 1 âm tiết tiếng Việt hoàn chỉnh, không đổi thanh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ToneObservation {
    pub key: ToneKey,
    pub pos: TonePos,
}

/// 3 bộ đếm vị trí dấu thanh cho 1 `ToneKey`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ToneCounters {
    pub before: u16,
    pub inside: u16,
    pub after: u16,
}

impl ToneCounters {
    pub(crate) fn total(self) -> u32 {
        u32::from(self.before) + u32::from(self.inside) + u32::from(self.after)
    }

    /// Ghi nhận 1 mẫu mới; nếu tổng >= 128 thì chia đôi từng bộ đếm trước khi cộng.
    pub(crate) fn record(&mut self, pos: TonePos) {
        if self.total() >= 128 {
            self.before /= 2;
            self.inside /= 2;
            self.after /= 2;
        }
        match pos {
            TonePos::Before => self.before = self.before.saturating_add(1),
            TonePos::Inside => self.inside = self.inside.saturating_add(1),
            TonePos::After => self.after = self.after.saturating_add(1),
        }
    }

    /// Trả về vị trí trội nếu đủ tin cậy (`n >= 20 && 100 * max >= 95 * n`).
    pub(crate) fn dominant(self) -> Option<TonePos> {
        let n = self.total();
        if n < 20 {
            return None;
        }
        let (pos, max_count) = [
            (TonePos::Before, u32::from(self.before)),
            (TonePos::Inside, u32::from(self.inside)),
            (TonePos::After, u32::from(self.after)),
        ]
        .into_iter()
        .max_by_key(|&(_, c)| c)?;
        (100 * max_count >= 95 * n).then_some(pos)
    }
}

pub(crate) const MAX_TONE_GROUPS: usize = 80;
pub(crate) const MAX_LEARN_ENTRIES: usize = 256;
pub(crate) const MAX_TSV_BYTES: usize = 65_536;
pub(crate) const MAX_FIELD_BYTES: usize = 48;
pub(crate) const TSV_VERSION: u16 = 1;

/// Hồ sơ thứ tự dấu thanh cá nhân, khởi tạo lạnh, giới hạn tối đa 80 nhóm.
#[derive(Clone, Debug, Default)]
pub(crate) struct ToneProfile {
    groups: BTreeMap<ToneKey, ToneCounters>,
}

impl ToneProfile {
    pub(crate) fn record(&mut self, obs: ToneObservation) -> bool {
        if let Some(c) = self.groups.get_mut(&obs.key) {
            c.record(obs.pos);
            return true;
        }
        if self.groups.len() >= MAX_TONE_GROUPS {
            return false;
        }
        let mut c = ToneCounters::default();
        c.record(obs.pos);
        self.groups.insert(obs.key, c);
        true
    }

    pub(crate) fn dominant(&self, key: ToneKey) -> Option<TonePos> {
        self.groups.get(&key).and_then(|c| c.dominant())
    }

    /// Trả về `+4` nếu thứ tự dấu của ứng viên Việt trái hẳn hồ sơ đủ tin cậy, còn lại `0`.
    pub(crate) fn bonus(&self, obs: Option<ToneObservation>) -> i16 {
        let Some(obs) = obs else {
            return 0;
        };
        match self.dominant(obs.key) {
            Some(dom) if dom != obs.pos => 4,
            _ => 0,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_counters(&mut self, key: ToneKey, counters: ToneCounters) {
        self.groups.insert(key, counters);
    }

    #[cfg(test)]
    pub(crate) fn get_counters(&self, key: ToneKey) -> Option<ToneCounters> {
        self.groups.get(&key).copied()
    }
}

/// Khóa học cá nhân (dùng ID nội bộ trong RAM; TSV lưu dạng chuỗi chuẩn hóa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LearnKey {
    L1 {
        prev1: u16,
        collision_id: u16,
    },
    L2 {
        prev2: u16,
        prev1: u16,
        collision_id: u16,
    },
}

impl LearnKey {
    fn collision_id(self) -> u16 {
        match self {
            Self::L1 { collision_id, .. } | Self::L2 { collision_id, .. } => collision_id,
        }
    }

    fn context_pair(self) -> (u16, u16) {
        match self {
            Self::L1 { prev1, .. } => (CTX_NONE, prev1),
            Self::L2 { prev2, prev1, .. } => (prev2, prev1),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LearnEntry {
    /// Chuỗi raw chữ thường (lưu để ghi ra TSV vì `K` chỉ lưu packed u64).
    pub raw: String,
    /// Trọng số gốc tại `last_day` trong `[-5, +5]`.
    pub weight: i8,
    pub raw_votes: u8,
    pub vi_votes: u8,
    /// Số ngày kể từ 1970-01-01 của lần phản hồi cuối.
    pub last_day: i32,
}

impl LearnEntry {
    /// Áp dụng decay 30 ngày từ `last_day` tới `today` (không thay đổi gốc, không âm khi đồng hồ lùi).
    pub(crate) fn effective_weight(&self, today: i32) -> i8 {
        if self.weight == 0 || today <= self.last_day {
            return self.weight;
        }
        let elapsed = today - self.last_day;
        let steps = (elapsed / 30).min(10) as i8;
        if self.weight > 0 {
            (self.weight - steps).max(0)
        } else {
            (self.weight + steps).min(0)
        }
    }
}

/// Chuyển `YYYY-MM-DD` thành số ngày kể từ `1970-01-01` (thuật toán Howard Hinnant).
pub(crate) fn parse_ymd(s: &str) -> Option<i32> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let max_d = days_in_month(y, m);
    if d > max_d {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

pub(crate) fn format_ymd(days: i32) -> String {
    let (y, m, d) = civil_from_days(days.max(0));
    format!("{y:04}-{m:02}-{d:02}")
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i32 {
    let y = y - i32::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i32 - 719_468
}

fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i32 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i32::from(m <= 2);
    (y, m, d)
}

/// Ngày mặc định nếu app chưa truyền ngày (2026-01-01).
const DEFAULT_TODAY: i32 = 20_454;

/// Kho học cá nhân (`ToneProfile` + trọng số L1/L2 + điểm dẫn xuất G).
#[derive(Clone, Debug)]
pub(crate) struct LearningStore {
    pub enabled: bool,
    pub tone: ToneProfile,
    entries: BTreeMap<LearnKey, LearnEntry>,
    derived_g: BTreeMap<u16, i8>,
    today: i32,
    dirty: bool,
    /// File TSV có header phiên bản tương lai (>1): không ghi đè để tránh mất dữ liệu.
    readonly_future_version: bool,
}

impl Default for LearningStore {
    fn default() -> Self {
        Self {
            enabled: true,
            tone: ToneProfile::default(),
            entries: BTreeMap::new(),
            derived_g: BTreeMap::new(),
            today: DEFAULT_TODAY,
            dirty: false,
            readonly_future_version: false,
        }
    }
}

impl LearningStore {
    pub(crate) fn set_today_ymd(&mut self, ymd: &str) {
        if let Some(days) = parse_ymd(ymd) {
            self.today = days;
            self.recompute_g();
        }
    }

    pub(crate) fn clear(&mut self) {
        self.tone = ToneProfile::default();
        self.entries.clear();
        self.derived_g.clear();
        self.dirty = true;
    }

    pub(crate) fn take_dirty(&mut self) -> bool {
        let d = self.dirty;
        self.dirty = false;
        d
    }

    pub(crate) fn record_tone(&mut self, obs: ToneObservation) {
        if self.enabled && self.tone.record(obs) {
            self.dirty = true;
        }
    }

    pub(crate) fn tone_bonus(&self, obs: Option<ToneObservation>) -> i16 {
        if !self.enabled {
            return 0;
        }
        self.tone.bonus(obs)
    }

    /// `P = first_nonzero(L2, L1, G, 0)`. Khóa G không cộng thêm vào L1/L2.
    pub(crate) fn personal_score(&self, prev2: u16, prev1: u16, collision_id: u16) -> i16 {
        if !self.enabled {
            return 0;
        }
        if let Some(e) = self.entries.get(&LearnKey::L2 {
            prev2,
            prev1,
            collision_id,
        }) {
            let w = e.effective_weight(self.today);
            if w != 0 {
                return i16::from(w.clamp(-5, 5));
            }
        }
        if let Some(e) = self.entries.get(&LearnKey::L1 {
            prev1,
            collision_id,
        }) {
            let w = e.effective_weight(self.today);
            if w != 0 {
                return i16::from(w.clamp(-5, 5));
            }
        }
        if let Some(&w) = self.derived_g.get(&collision_id)
            && w != 0
        {
            return i16::from(w.clamp(-2, 2));
        }
        0
    }

    /// Chốt một phản hồi `Esc` hai chiều vào L1 hoặc L2 theo Spec 2.3.
    /// Trả về `true` nếu có ghi nhận thay đổi.
    pub(crate) fn apply_feedback(
        &mut self,
        lex: Lexicon<'_>,
        prev2: u16,
        prev1: u16,
        collision_id: u16,
        raw_lower: &str,
        choose_raw: bool,
    ) -> bool {
        if !self.enabled || self.readonly_future_version {
            return false;
        }
        if prev1 == CTX_NONE || prev1 == CTX_UNK {
            return false;
        }
        let key = if lex.is_generic_left(prev1) {
            if prev2 == CTX_NONE || prev2 == CTX_UNK {
                return false;
            }
            LearnKey::L2 {
                prev2,
                prev1,
                collision_id,
            }
        } else if prev1 >= CTX_VOCAB_START {
            LearnKey::L1 {
                prev1,
                collision_id,
            }
        } else {
            return false;
        };

        let dir: i8 = if choose_raw { 1 } else { -1 };
        if let Some(existing) = self.entries.get_mut(&key) {
            let eff = existing.effective_weight(self.today);
            let next = if eff == 0 || eff.signum() == dir {
                (eff + 2 * dir).clamp(-5, 5)
            } else {
                (eff + 3 * dir).clamp(-5, 5)
            };
            existing.weight = next;
            if choose_raw {
                existing.raw_votes = existing.raw_votes.saturating_add(1);
            } else {
                existing.vi_votes = existing.vi_votes.saturating_add(1);
            }
            existing.last_day = self.today;
        } else {
            self.ensure_capacity();
            self.entries.insert(
                key,
                LearnEntry {
                    raw: raw_lower.to_string(),
                    weight: 2 * dir,
                    raw_votes: u8::from(choose_raw),
                    vi_votes: u8::from(!choose_raw),
                    last_day: self.today,
                },
            );
        }

        self.recompute_g();
        self.dirty = true;
        true
    }

    fn ensure_capacity(&mut self) {
        if self.entries.len() < MAX_LEARN_ENTRIES {
            return;
        }
        let today = self.today;
        self.entries.retain(|_, e| e.effective_weight(today) != 0);
        while self.entries.len() >= MAX_LEARN_ENTRIES {
            let victim = self
                .entries
                .iter()
                .min_by_key(|(_, e)| (e.effective_weight(today).abs(), e.last_day))
                .map(|(&k, _)| k);
            let Some(k) = victim else { break };
            self.entries.remove(&k);
        }
    }

    /// Tính lại `G` dẫn xuất từ các khóa L1/L2 còn hiệu lực (tối thiểu 4 phiếu, 3 ngữ cảnh, >=80%).
    pub(crate) fn recompute_g(&mut self) {
        #[derive(Default)]
        struct CollAgg {
            raw_votes: u32,
            vi_votes: u32,
            ctxs: BTreeSet<(u16, u16)>,
        }
        self.derived_g.clear();
        let mut by_coll: BTreeMap<u16, CollAgg> = BTreeMap::new();
        for (&k, e) in &self.entries {
            if e.effective_weight(self.today) == 0 {
                continue;
            }
            let agg = by_coll.entry(k.collision_id()).or_default();
            agg.raw_votes += u32::from(e.raw_votes);
            agg.vi_votes += u32::from(e.vi_votes);
            agg.ctxs.insert(k.context_pair());
        }
        for (cid, agg) in by_coll {
            let total = agg.raw_votes + agg.vi_votes;
            if total >= 4 && agg.ctxs.len() >= 3 {
                if 100 * agg.raw_votes >= 80 * total {
                    self.derived_g.insert(cid, 2);
                } else if 100 * agg.vi_votes >= 80 * total {
                    self.derived_g.insert(cid, -2);
                }
            }
        }
    }

    /// Đọc `learn.tsv` (Spec 3.2): giới hạn 64 KiB, bỏ qua dòng lỗi, không ghi đè header tương lai.
    pub(crate) fn load_tsv(&mut self, text: &str, lex: Lexicon<'_>) {
        if text.len() > MAX_TSV_BYTES {
            return;
        }
        let mut lines = text.lines();
        let Some(first) = lines.next() else {
            return;
        };
        let first = first.strip_prefix('\u{feff}').unwrap_or(first);
        let mut hdr = first.split('\t');
        let (Some("CUA_LEARN"), Some(ver_s), None) = (hdr.next(), hdr.next(), hdr.next()) else {
            return;
        };
        let Ok(ver) = ver_s.parse::<u16>() else {
            return;
        };
        if ver > TSV_VERSION {
            self.readonly_future_version = true;
            return;
        }
        if ver != TSV_VERSION {
            return;
        }

        self.entries.clear();
        self.tone = ToneProfile::default();
        self.readonly_future_version = false;

        let resolve_ctx = |s: &str| -> Option<u16> {
            if s.len() > MAX_FIELD_BYTES {
                return None;
            }
            if s == "@num" {
                Some(CTX_NUM)
            } else {
                lex.lookup_vocab(s).map(|v| v.id)
            }
        };

        for line in lines {
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.iter().any(|f| f.len() > MAX_FIELD_BYTES) {
                continue;
            }
            match fields.as_slice() {
                ["L1", p1_s, raw, w_s, rv_s, vv_s, date_s] => {
                    if self.entries.len() >= MAX_LEARN_ENTRIES {
                        continue;
                    }
                    let (Some(p1), Some(coll), Ok(w), Ok(rv), Ok(vv), Some(day)) = (
                        resolve_ctx(p1_s),
                        lex.lookup_collision(raw),
                        w_s.parse::<i8>(),
                        rv_s.parse::<u8>(),
                        vv_s.parse::<u8>(),
                        parse_ymd(date_s),
                    ) else {
                        continue;
                    };
                    if !(-5..=5).contains(&w) || w == 0 {
                        continue;
                    }
                    let entry = LearnEntry {
                        raw: raw.to_ascii_lowercase(),
                        weight: w,
                        raw_votes: rv,
                        vi_votes: vv,
                        last_day: day,
                    };
                    if entry.effective_weight(self.today) == 0 {
                        continue;
                    }
                    self.entries.insert(
                        LearnKey::L1 {
                            prev1: p1,
                            collision_id: coll.id,
                        },
                        entry,
                    );
                }
                ["L2", p2_s, p1_s, raw, w_s, rv_s, vv_s, date_s] => {
                    if self.entries.len() >= MAX_LEARN_ENTRIES {
                        continue;
                    }
                    let (Some(p2), Some(p1), Some(coll), Ok(w), Ok(rv), Ok(vv), Some(day)) = (
                        resolve_ctx(p2_s),
                        resolve_ctx(p1_s),
                        lex.lookup_collision(raw),
                        w_s.parse::<i8>(),
                        rv_s.parse::<u8>(),
                        vv_s.parse::<u8>(),
                        parse_ymd(date_s),
                    ) else {
                        continue;
                    };
                    if !(-5..=5).contains(&w) || w == 0 {
                        continue;
                    }
                    let entry = LearnEntry {
                        raw: raw.to_ascii_lowercase(),
                        weight: w,
                        raw_votes: rv,
                        vi_votes: vv,
                        last_day: day,
                    };
                    if entry.effective_weight(self.today) == 0 {
                        continue;
                    }
                    self.entries.insert(
                        LearnKey::L2 {
                            prev2: p2,
                            prev1: p1,
                            collision_id: coll.id,
                        },
                        entry,
                    );
                }
                ["T", tk_s, coda_s, shaped_s, bef_s, ins_s, aft_s] => {
                    if self.tone.groups.len() >= MAX_TONE_GROUPS {
                        continue;
                    }
                    let mut chars = tk_s.chars();
                    let (Some(tk), None) = (chars.next(), chars.next()) else {
                        continue;
                    };
                    if !matches!(tk, 's' | 'f' | 'r' | 'x' | 'j') {
                        continue;
                    }
                    let Some(coda) = Coda::parse(coda_s) else {
                        continue;
                    };
                    let shaped = match *shaped_s {
                        "0" => false,
                        "1" => true,
                        _ => continue,
                    };
                    let (Ok(before), Ok(inside), Ok(after)) = (
                        bef_s.parse::<u16>(),
                        ins_s.parse::<u16>(),
                        aft_s.parse::<u16>(),
                    ) else {
                        continue;
                    };
                    if u32::from(before) + u32::from(inside) + u32::from(after) == 0 {
                        continue;
                    }
                    self.tone.groups.insert(
                        ToneKey {
                            tone_key: tk,
                            coda,
                            shaped,
                        },
                        ToneCounters {
                            before,
                            inside,
                            after,
                        },
                    );
                }
                _ => {}
            }
        }
        self.recompute_g();
        self.dirty = false;
    }

    /// Xuất `learn.tsv` (giữ nguyên `weight` & `last_day` gốc để không decay hai lần).
    /// Trả về `None` nếu file gốc có phiên bản tương lai (>1) hoặc học đang tắt.
    pub(crate) fn export_tsv(&self, lex: Lexicon<'_>) -> Option<String> {
        if !self.enabled || self.readonly_future_version {
            return None;
        }
        let ctx_str = |id: u16| -> Option<&str> {
            if id == CTX_NUM {
                Some("@num")
            } else {
                lex.vocab_word(id)
            }
        };
        let mut out = format!("CUA_LEARN\t{TSV_VERSION}\n");
        for (&key, e) in &self.entries {
            if e.effective_weight(self.today) == 0 {
                continue;
            }
            let date = format_ymd(e.last_day);
            match key {
                LearnKey::L1 { prev1, .. } => {
                    let Some(p1) = ctx_str(prev1) else { continue };
                    out.push_str(&format!(
                        "L1\t{p1}\t{}\t{}\t{}\t{}\t{date}\n",
                        e.raw, e.weight, e.raw_votes, e.vi_votes
                    ));
                }
                LearnKey::L2 { prev2, prev1, .. } => {
                    let (Some(p2), Some(p1)) = (ctx_str(prev2), ctx_str(prev1)) else {
                        continue;
                    };
                    out.push_str(&format!(
                        "L2\t{p2}\t{p1}\t{}\t{}\t{}\t{}\t{date}\n",
                        e.raw, e.weight, e.raw_votes, e.vi_votes
                    ));
                }
            }
        }
        for (&tk, &c) in &self.tone.groups {
            if c.total() == 0 {
                continue;
            }
            out.push_str(&format!(
                "T\t{}\t{}\t{}\t{}\t{}\t{}\n",
                tk.tone_key,
                tk.coda.as_str(),
                u8::from(tk.shaped),
                c.before,
                c.inside,
                c.after
            ));
        }
        Some(out)
    }

    #[cfg(test)]
    pub(crate) fn set_l1(&mut self, prev1: u16, collision_id: u16, weight: i8) {
        self.entries.insert(
            LearnKey::L1 {
                prev1,
                collision_id,
            },
            LearnEntry {
                raw: String::new(),
                weight: weight.clamp(-5, 5),
                raw_votes: 1,
                vi_votes: 0,
                last_day: self.today,
            },
        );
    }

    #[cfg(test)]
    pub(crate) fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_counters_nguong_tin_cay_va_chia_doi() {
        let mut c = ToneCounters::default();
        for _ in 0..19 {
            c.record(TonePos::After);
        }
        assert_eq!(c.dominant(), None);

        c.record(TonePos::Before);
        assert_eq!(c.dominant(), Some(TonePos::After));

        c.record(TonePos::Before);
        assert_eq!(c.dominant(), None);

        let c18 = ToneCounters {
            before: 2,
            inside: 0,
            after: 18,
        };
        assert_eq!(c18.dominant(), None);

        let mut big = ToneCounters {
            before: 0,
            inside: 0,
            after: 128,
        };
        big.record(TonePos::After);
        assert_eq!(big.after, 65);
        assert_eq!(big.dominant(), Some(TonePos::After));
    }

    #[test]
    fn tone_profile_khong_ro_sang_nhom_shaped_khac() {
        let mut p = ToneProfile::default();
        let shaped_key = ToneKey {
            tone_key: 's',
            coda: Coda::T,
            shaped: true,
        };
        let plain_key = ToneKey {
            tone_key: 's',
            coda: Coda::T,
            shaped: false,
        };
        for _ in 0..20 {
            p.record(ToneObservation {
                key: shaped_key,
                pos: TonePos::After,
            });
        }
        assert_eq!(
            p.bonus(Some(ToneObservation {
                key: shaped_key,
                pos: TonePos::Before,
            })),
            4
        );
        assert_eq!(
            p.bonus(Some(ToneObservation {
                key: plain_key,
                pos: TonePos::Before,
            })),
            0
        );
    }

    #[test]
    fn ymd_roundtrip_va_decay_30_ngay() {
        let d1 = parse_ymd("2026-12-25").unwrap();
        assert_eq!(format_ymd(d1), "2026-12-25");
        assert_eq!(parse_ymd("2026-02-29"), None);
        assert_eq!(parse_ymd("2024-02-29").map(format_ymd), Some("2024-02-29".into()));

        let e = LearnEntry {
            raw: "this".into(),
            weight: 4,
            raw_votes: 2,
            vi_votes: 0,
            last_day: d1,
        };
        // Đồng hồ quay ngược: không tạo thêm điểm.
        assert_eq!(e.effective_weight(d1 - 100), 4);
        assert_eq!(e.effective_weight(d1 + 29), 4);
        assert_eq!(e.effective_weight(d1 + 30), 3);
        assert_eq!(e.effective_weight(d1 + 120), 0);
    }

    #[test]
    fn tsv_roundtrip_future_version_va_dan_xuat_g() {
        let lex = Lexicon::builtin().unwrap();
        let mut store = LearningStore::default();
        store.set_today_ymd("2026-12-25");

        let cid = lex.lookup_collision("this").unwrap().id;
        let p_chon = lex.lookup_vocab("chọn").unwrap().id;
        let p_xem = lex.lookup_vocab("xem").unwrap().id;
        let p_dung = lex.lookup_vocab("dùng").unwrap().id;

        // 4 phiếu trên 3 ngữ cảnh khác nhau -> kích hoạt G = +2.
        assert!(store.apply_feedback(lex, CTX_NONE, p_chon, cid, "this", true));
        assert!(store.apply_feedback(lex, CTX_NONE, p_xem, cid, "this", true));
        assert!(store.apply_feedback(lex, CTX_NONE, p_dung, cid, "this", true));
        assert!(store.apply_feedback(lex, CTX_NONE, p_chon, cid, "this", true));
        // Ngữ cảnh lạ hưởng G = +2.
        let p_hoc = lex.lookup_vocab("học").unwrap().id;
        assert_eq!(store.personal_score(CTX_NONE, p_hoc, cid), 2);
        // Ngữ cảnh có L1 lấy L1 (+4), không cộng thêm G.
        assert_eq!(store.personal_score(CTX_NONE, p_chon, cid), 4);

        // Phản hồi ngược: bước 3 (+4 -> +1).
        assert!(store.apply_feedback(lex, CTX_NONE, p_chon, cid, "this", false));
        assert_eq!(store.personal_score(CTX_NONE, p_chon, cid), 1);

        // Export & Load lại khớp hoàn toàn (không ghi dòng G).
        let tsv = store.export_tsv(lex).unwrap();
        assert!(!tsv.contains("\nG\t"));
        let mut loaded = LearningStore::default();
        loaded.set_today_ymd("2026-12-25");
        loaded.load_tsv(&tsv, lex);
        assert_eq!(loaded.personal_score(CTX_NONE, p_chon, cid), 1);
        assert_eq!(loaded.personal_score(CTX_NONE, p_hoc, cid), 2);

        // Header phiên bản tương lai -> không ghi đè.
        let mut future = LearningStore::default();
        future.load_tsv("CUA_LEARN\t2\nL1\tchọn\tthis\t2\t1\t0\t2026-12-25\n", lex);
        assert_eq!(future.export_tsv(lex), None);

        // Dòng rác / từ không có trong V bị bỏ qua an toàn.
        let mut corrupt = LearningStore::default();
        corrupt.set_today_ymd("2026-12-25");
        corrupt.load_tsv(
            "CUA_LEARN\t1\nBAD\tLINE\nL1\ttu_la_khong_co\tthis\t2\t1\t0\t2026-12-25\nL1\tchọn\tthis\t2\t1\t0\t2026-12-25\n",
            lex,
        );
        assert_eq!(corrupt.entry_count(), 1);
        assert_eq!(corrupt.personal_score(CTX_NONE, p_chon, cid), 2);
    }
}
