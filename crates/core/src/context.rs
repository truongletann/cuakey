//! Trạng thái hiển thị (`Presentation`), ngữ cảnh 2 từ trái (`prev2`, `prev1`),
//! phân lớp ngôn ngữ và công thức chấm điểm cố định P2 (`D = B + C + P`).

#![allow(dead_code)]

use crate::learning::{LearningStore, ToneObservation};
use crate::lexicon::{
    CTX_NONE, CTX_NUM, CTX_UNK, FLAG_AMBIGUOUS, FLAG_EN, FLAG_VI, Lexicon,
};

/// Trạng thái hiển thị tách riêng khỏi trạng thái Telex bên trong `Word`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presentation {
    /// Hiển thị kết quả Telex từ `Word::display()`.
    Vietnamese,
    /// Tạm hiển thị `Word::raw()` trong lúc `Word` vẫn chạy Telex ngầm.
    DeferredRaw,
    /// Đã chốt hiển thị raw (bypass hoặc `Word` đã vào `Mode::Raw`).
    ConfirmedRaw,
}

/// Phân lớp ngôn ngữ của một token đã chốt (không tự suy từ `!valid_complete`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordClass {
    StrongVi,
    StrongEn,
    Ambiguous,
    Neutral,
    Protected,
}

/// Nguồn gốc của kết quả token để tránh dự đoán độ tin cậy thấp tự củng cố.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Provenance {
    UnambiguousTelex,
    ExplicitUser,
    ContextPrediction,
    ProtectedLiteral,
    Reconstructed,
    Unknown,
}

/// Loại ranh giới từ tầng ứng dụng cung cấp (không giả định Unknown là Space vật lý).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryKind {
    PhysicalSpace,
    OtherWhitespace,
    Punctuation,
    Unknown,
}

impl BoundaryKind {
    pub(crate) fn from_char(c: char) -> Self {
        if c == ' ' {
            Self::PhysicalSpace
        } else if c.is_whitespace() {
            Self::OtherWhitespace
        } else {
            Self::Punctuation
        }
    }
}

/// Quyết định chọn giữa hai ứng viên hợp lệ (`raw` vs `vi`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Vietnamese,
    Raw,
}

/// Bảng dự phòng tối thiểu nếu blob tĩnh bị lỗi khi tải (không panic trong hook).
const FALLBACK_ENGLISH: &[&str] = &[
    "is", "if", "of", "or", "us", "her", "hex", "per", "how", "soon", "row",
];

/// Chi tiết các thành phần điểm theo Spec 1.2 (phục vụ kiểm thử 40 fixture số học).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScoreBreakdown {
    pub collision_id: u16,
    pub prior: i16,
    pub case: i16,
    pub tone: i16,
    pub streak: i16,
    pub b: i16,
    pub c: i16,
    pub p: i16,
    pub d: i16,
}

impl ScoreBreakdown {
    pub(crate) fn decision(self) -> Decision {
        if self.d > 0 {
            Decision::Raw
        } else {
            Decision::Vietnamese
        }
    }
}

fn is_title_case(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_uppercase()
        && s.len() >= 2
        && chars.all(|c| c.is_ascii_lowercase())
}

fn is_all_caps_ascii(s: &str) -> bool {
    s.len() >= 2 && s.chars().all(|c| c.is_ascii_uppercase())
}

/// Kiểm tra một từ (có thể có dấu tiếng Việt) có phải toàn chữ hoa (>= 2 ký tự chữ).
pub(crate) fn is_all_caps_word(s: &str) -> bool {
    let mut count = 0usize;
    for c in s.chars() {
        if c.is_alphabetic() {
            if !c.is_uppercase() {
                return false;
            }
            count += 1;
        }
    }
    count >= 2
}

/// Bản chụp cửa sổ ngữ cảnh trước một từ để phục hồi chính xác khi Esc lật sau Space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContextSnapshot {
    pub prev2: u16,
    pub prev1: u16,
    pub en_streak: u8,
    pub at_sentence_start: bool,
    pub prev1_all_caps: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Context {
    lex: Option<Lexicon<'static>>,
    prev2: u16,
    prev1: u16,
    en_streak: u8,
    at_sentence_start: bool,
    prev1_all_caps: bool,
    caps_lock: bool,
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

impl Context {
    pub(crate) fn new() -> Self {
        Self {
            lex: Lexicon::builtin(),
            prev2: CTX_NONE,
            prev1: CTX_NONE,
            en_streak: 0,
            at_sentence_start: true,
            prev1_all_caps: false,
            caps_lock: false,
        }
    }

    pub(crate) fn set_caps_lock(&mut self, caps_lock: bool) {
        self.caps_lock = caps_lock;
    }

    pub(crate) fn reset(&mut self) {
        self.prev2 = CTX_NONE;
        self.prev1 = CTX_NONE;
        self.en_streak = 0;
        self.at_sentence_start = true;
        self.prev1_all_caps = false;
    }

    pub(crate) fn on_sentence_end(&mut self) {
        self.reset();
    }

    /// Protected (bypass, macro, code, URL, backtick) ngắt cả cửa sổ ngữ cảnh và streak.
    pub(crate) fn record_protected(&mut self) {
        self.prev2 = CTX_NONE;
        self.prev1 = CTX_NONE;
        self.en_streak = 0;
        self.at_sentence_start = false;
        self.prev1_all_caps = false;
    }

    /// Số nguyên / số thập phân chuẩn hóa thành `CTX_NUM` (Neutral, ngắt streak).
    pub(crate) fn record_number(&mut self) {
        self.prev2 = self.prev1;
        self.prev1 = CTX_NUM;
        self.en_streak = 0;
        self.at_sentence_start = false;
        self.prev1_all_caps = false;
    }

    pub(crate) fn snapshot(&self) -> ContextSnapshot {
        ContextSnapshot {
            prev2: self.prev2,
            prev1: self.prev1,
            en_streak: self.en_streak,
            at_sentence_start: self.at_sentence_start,
            prev1_all_caps: self.prev1_all_caps,
        }
    }

    pub(crate) fn restore_snapshot(&mut self, snap: ContextSnapshot) {
        self.prev2 = snap.prev2;
        self.prev1 = snap.prev1;
        self.en_streak = snap.en_streak;
        self.at_sentence_start = snap.at_sentence_start;
        self.prev1_all_caps = snap.prev1_all_caps;
    }

    pub(crate) fn prev2(&self) -> u16 {
        self.prev2
    }

    pub(crate) fn prev1(&self) -> u16 {
        self.prev1
    }

    pub(crate) fn en_streak(&self) -> u8 {
        self.en_streak
    }

    pub(crate) fn lexicon(&self) -> Option<Lexicon<'static>> {
        self.lex
    }

    /// Quyết định trạng thái hiển thị trong lúc đang gõ (Spec 2.1):
    /// - `word_is_raw` -> `ConfirmedRaw`
    /// - `is_literal` hoặc hai ứng viên giống nhau -> `Vietnamese`
    /// - Collision hoàn chỉnh -> dùng `D`; chỉ cộng prefix hint khi `|C| < 8 && P == 0`
    /// - Prefix chưa hoàn chỉnh -> chỉ vào `DeferredRaw` khi có hint trong bảng `H`
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn preview(
        &self,
        raw: &str,
        display_differs: bool,
        word_is_raw: bool,
        is_literal: bool,
        has_dual: impl FnOnce() -> bool,
        tone_obs: impl FnOnce() -> Option<ToneObservation>,
        learning: &LearningStore,
        prev_pres: Presentation,
    ) -> Presentation {
        if word_is_raw {
            return Presentation::ConfirmedRaw;
        }
        if is_literal || !display_differs || !raw.is_ascii() {
            return Presentation::Vietnamese;
        }
        let Some(lex) = self.lex else {
            return Presentation::Vietnamese;
        };

        if lex.lookup_collision(raw).is_some()
            && has_dual()
            && let Some(sb) = self.score_collision(raw, tone_obs(), learning)
        {
            // Cụm mạnh (|C| >= 8) hoặc trọng số cá nhân (P != 0) quyết định trực tiếp, bỏ hint.
            if sb.c.abs() >= 8 || sb.p != 0 {
                return if sb.d > 0 {
                    Presentation::DeferredRaw
                } else {
                    Presentation::Vietnamese
                };
            }
            if sb.d > 0 {
                return Presentation::DeferredRaw;
            }
            if let Some(hint) = lex.lookup_prefix_hint(raw, self.prev1) {
                let h = sb.d + i16::from(hint);
                let defer = h >= 3 || (prev_pres == Presentation::DeferredRaw && h >= 1);
                return if defer {
                    Presentation::DeferredRaw
                } else {
                    Presentation::Vietnamese
                };
            }
            return Presentation::Vietnamese;
        }

        // Chưa phải collision hoàn chỉnh trong K: chỉ defer khi có bản ghi prefix hint cụ thể.
        if let Some(hint) = lex.lookup_prefix_hint(raw, self.prev1) {
            let h = i16::from(hint);
            let defer = h >= 3 || (prev_pres == Presentation::DeferredRaw && h >= 1);
            return if defer {
                Presentation::DeferredRaw
            } else {
                Presentation::Vietnamese
            };
        }
        Presentation::Vietnamese
    }

    /// Điểm `case` theo Spec 1.2:
    /// - TitleCase đầu câu: 0, giữa câu: +2.
    /// - ALL CAPS đứng riêng: +3, trong chuỗi toàn chữ hoa hoặc Caps Lock bật: 0.
    /// - Chỉ xét ít nhất 2 ký tự.
    pub(crate) fn case_score(&self, raw: &str) -> i16 {
        if raw.len() < 2 {
            return 0;
        }
        if is_all_caps_ascii(raw) {
            if self.prev1_all_caps || self.caps_lock {
                0
            } else {
                3
            }
        } else if is_title_case(raw) {
            if self.at_sentence_start { 0 } else { 2 }
        } else {
            0
        }
    }

    /// Điểm `streak` theo Spec 1.2: 0–1 → 0, 2–3 → +1, ≥4 → +2.
    pub(crate) fn streak_score(&self) -> i16 {
        match self.en_streak {
            0..=1 => 0,
            2..=3 => 1,
            _ => 2,
        }
    }

    /// Chấm điểm đầy đủ cho `raw` nếu nằm trong bảng collision `K`.
    pub(crate) fn score_collision(
        &self,
        raw: &str,
        tone_obs: Option<ToneObservation>,
        learning: &LearningStore,
    ) -> Option<ScoreBreakdown> {
        let lex = self.lex?;
        let coll = lex.lookup_collision(raw)?;
        let prior = coll.prior;
        let case = self.case_score(raw);
        let tone = learning.tone_bonus(tone_obs);
        let streak = self.streak_score();
        let b = (prior + case + tone + streak).clamp(-5, 5);

        let c = lex
            .lookup_trigram(self.prev2, self.prev1, coll.id)
            .or_else(|| lex.lookup_bigram(self.prev1, coll.id))
            .unwrap_or(0);
        let p = learning.personal_score(self.prev2, self.prev1, coll.id);
        let d = b + c + p;
        Some(ScoreBreakdown {
            collision_id: coll.id,
            prior,
            case,
            tone,
            streak,
            b,
            c,
            p,
            d,
        })
    }

    /// Quyết định ngôn ngữ ở thời điểm commit khi từ có đủ hai ứng viên hợp lệ.
    /// Trả về `(Decision, is_in_collision_table)`.
    pub(crate) fn decide_commit(
        &self,
        raw: &str,
        tone_obs: Option<ToneObservation>,
        learning: &LearningStore,
    ) -> (Decision, bool) {
        if self.lex.is_none() {
            let d = if FALLBACK_ENGLISH.contains(&raw.to_ascii_lowercase().as_str()) {
                Decision::Raw
            } else {
                Decision::Vietnamese
            };
            return (d, true);
        }
        match self.score_collision(raw, tone_obs, learning) {
            Some(sb) => (sb.decision(), true),
            // Spec 1.1 Row 8: không có trong bảng collision thì giữ Telex hợp lệ.
            None => (Decision::Vietnamese, false),
        }
    }

    /// Cập nhật `prev2`, `prev1` và `en_streak` sau khi chốt một từ bình thường.
    pub(crate) fn record_word(
        &mut self,
        committed: &str,
        provenance: Provenance,
        is_collision: bool,
    ) {
        let lower = committed.to_lowercase();
        let vocab = self.lex.and_then(|l| l.lookup_vocab(&lower));
        let id = vocab.map_or(CTX_UNK, |v| v.id);

        let class = match provenance {
            Provenance::ProtectedLiteral => WordClass::Protected,
            Provenance::UnambiguousTelex if !is_collision => WordClass::StrongVi,
            Provenance::ContextPrediction if is_collision => WordClass::Ambiguous,
            Provenance::ExplicitUser if is_collision => {
                if committed.is_ascii() {
                    WordClass::StrongEn
                } else {
                    WordClass::StrongVi
                }
            }
            _ => match vocab.map(|v| v.class_bits()) {
                Some(FLAG_VI) => WordClass::StrongVi,
                Some(FLAG_EN) => WordClass::StrongEn,
                Some(FLAG_AMBIGUOUS) => WordClass::Ambiguous,
                _ => WordClass::Neutral,
            },
        };

        match class {
            WordClass::Protected => {
                self.record_protected();
                return;
            }
            WordClass::StrongEn => {
                self.en_streak = self.en_streak.saturating_add(1).min(4);
            }
            WordClass::StrongVi | WordClass::Ambiguous | WordClass::Neutral => {
                self.en_streak = 0;
            }
        }

        self.prev2 = self.prev1;
        self.prev1 = id;
        self.at_sentence_start = false;
        self.prev1_all_caps = is_all_caps_word(committed);
    }

    #[cfg(test)]
    pub(crate) fn set_state_for_test(
        &mut self,
        prev2: u16,
        prev1: u16,
        en_streak: u8,
        at_sentence_start: bool,
        prev1_all_caps: bool,
    ) {
        self.prev2 = prev2;
        self.prev1 = prev1;
        self.en_streak = en_streak;
        self.at_sentence_start = at_sentence_start;
        self.prev1_all_caps = prev1_all_caps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learning::{Coda, ToneCounters, ToneKey, TonePos};

    fn id_of(ctx: &Context, w: &str) -> u16 {
        match w {
            "∅" => CTX_NONE,
            "NUM" => CTX_NUM,
            other => ctx
                .lexicon()
                .unwrap()
                .lookup_vocab(other)
                .unwrap_or_else(|| panic!("thiếu từ {other:?} trong V"))
                .id,
        }
    }

    #[test]
    fn bon_muoi_fixture_cham_diem_spec_1_3() {
        let mut ctx = Context::new();
        let lex = ctx.lexicon().unwrap();

        #[allow(clippy::type_complexity)]
        let cases: &[(&str, &str, &str, u8, i16, i16, i16, i16, i16, i16, i16, i16, Decision)] = &[
            // (prev2, prev1, raw, en_streak_count, prior, case, tone, streak, c, p, d, want_dec)
            // Note: tuple = (p2, p1, raw, streak_words, prior, case, tone_sim, streak_pts, c, p_sim, d, _, dec)
            ("cái", "bug", "as", 0, -2, 0, 0, 0, -10, 0, -12, 0, Decision::Vietnamese),
            ("∅", "cast", "as", 0, -2, 0, 0, 0, 8, 0, 6, 0, Decision::Raw),
            ("∅", "dùng", "as", 0, -2, 0, 0, 0, 8, 0, 6, 0, Decision::Raw),
            ("∅", "châu", "As", 0, -2, 2, 0, 0, -8, 0, -8, 0, Decision::Vietnamese),
            ("∅", "mã", "AS", 0, -2, 3, 0, 0, 0, 0, 1, 0, Decision::Raw),
            ("∅", "hàm", "cos", 0, -3, 0, 0, 0, 8, 0, 5, 0, Decision::Raw),
            ("source", "code", "cos", 2, -3, 0, 0, 1, 0, 0, -2, 0, Decision::Vietnamese),
            ("∅", "∅", "cos", 4, -3, 0, 0, 2, 0, 0, -1, 0, Decision::Vietnamese),
            ("∅", "∅", "as", 4, -2, 0, 0, 2, 0, 0, 0, 0, Decision::Vietnamese),
            ("∅", "dùng", "Rust", 0, 1, 2, 0, 0, 8, 0, 11, 0, Decision::Raw),
            ("∅", "học", "rust", 0, 1, 0, 0, 0, 8, 0, 9, 0, Decision::Raw),
            ("mua", "NUM", "list", 0, 1, 0, 0, 0, -10, 0, -9, 0, Decision::Vietnamese),
            ("tạo", "NUM", "list", 0, 1, 0, 0, 0, 10, 0, 11, 0, Decision::Raw),
            ("mua", "một", "list", 0, 1, 0, 0, 0, -10, 0, -9, 0, Decision::Vietnamese),
            ("tạo", "một", "list", 0, 1, 0, 0, 0, 10, 0, 11, 0, Decision::Raw),
            ("∅", "bánh", "test", 0, 2, 0, 4, 0, -8, 0, -3, 0, Decision::Vietnamese),
            ("∅", "chạy", "test", 0, 2, 0, 0, 0, 8, 0, 10, 0, Decision::Raw),
            ("∅", "dây", "cost", 0, 3, 0, 4, 0, -8, 0, -3, 0, Decision::Vietnamese),
            ("∅", "bé", "us", 0, 2, 0, 0, 0, -8, 0, -6, 0, Decision::Vietnamese),
            ("∅", "mập", "us", 0, 2, 0, 0, 0, -8, 0, -6, 0, Decision::Vietnamese),
            ("∅", "ở", "US", 0, 2, 3, 0, 0, 0, 0, 5, 0, Decision::Raw),
            ("∅", "giá", "MAX", 0, 0, 3, 0, 0, 0, 0, 3, 0, Decision::Raw),
            ("∅", "nước", "Mix", 0, 0, 2, 0, 0, -8, 0, -6, 0, Decision::Vietnamese),
            ("∅", "cái", "this", 0, 0, 0, 0, 0, 8, 0, 8, 0, Decision::Raw),
            ("∅", "check", "this", 0, 0, 0, 0, 0, 8, 0, 8, 0, Decision::Raw),
            ("∅", "kỳ", "this", 0, 0, 0, 0, 0, -8, 0, -8, 0, Decision::Vietnamese),
            ("∅", "làm", "low", 0, 0, 0, 0, 0, -8, 0, -8, 0, Decision::Vietnamese),
            ("∅", "higher", "low", 0, 0, 0, 0, 0, 8, 0, 8, 0, Decision::Raw),
            ("∅", "chim", "host", 0, 1, 0, 0, 0, -8, 0, -7, 0, Decision::Vietnamese),
            ("∅", "đọc", "docs", 0, 1, 0, 0, 0, 8, 0, 9, 0, Decision::Raw),
            ("∅", "nói", "docs", 0, 1, 0, 0, 0, -8, 0, -7, 0, Decision::Vietnamese),
            ("∅", "thắt", "now", 0, 1, 0, 0, 0, -8, 0, -7, 0, Decision::Vietnamese),
            ("∅", "∅", "is", 0, 3, 0, 0, 0, 0, 0, 3, 0, Decision::Raw),
            ("∅", "∅", "rust", 0, 1, 0, 0, 0, 0, 0, 1, 0, Decision::Raw),
            ("∅", "∅", "this", 0, 0, 0, 0, 0, 0, 0, 0, 0, Decision::Vietnamese),
            ("∅", "∅", "as", 0, -2, 0, 0, 0, 0, 0, -2, 0, Decision::Vietnamese),
            ("∅", "một", "list", 0, 1, 0, 0, 0, 0, -2, -1, 0, Decision::Vietnamese),
            ("∅", "chọn", "this", 0, 0, 0, 0, 0, 0, 2, 2, 0, Decision::Raw),
            ("∅", "∅", "cast", 0, 2, 0, 0, 0, 0, 0, 2, 0, Decision::Raw),
            ("∅", "∅", "us", 0, 2, 0, 0, 0, 0, 0, 2, 0, Decision::Raw),
        ];
        assert_eq!(cases.len(), 40);

        for (
            idx,
            &(p2_s, p1_s, raw, streak_words, w_prior, w_case, w_tone, w_streak, w_c, w_p, w_d, _, w_dec),
        ) in cases.iter().enumerate()
        {
            let p2 = id_of(&ctx, p2_s);
            let p1 = id_of(&ctx, p1_s);
            let at_start = p1 == CTX_NONE && streak_words == 0;
            ctx.set_state_for_test(p2, p1, streak_words, at_start, false);

            let mut learning = LearningStore::default();
            let tone_obs = if w_tone > 0 {
                let key = ToneKey {
                    tone_key: 's',
                    coda: Coda::T,
                    shaped: false,
                };
                learning.tone.set_counters(
                    key,
                    ToneCounters {
                        before: 0,
                        inside: 0,
                        after: 20,
                    },
                );
                Some(ToneObservation {
                    key,
                    pos: TonePos::Before,
                })
            } else {
                None
            };
            if w_p != 0 {
                let cid = lex.lookup_collision(raw).unwrap().id;
                learning.set_l1(p1, cid, w_p as i8);
            }

            let sb = ctx
                .score_collision(raw, tone_obs, &learning)
                .unwrap_or_else(|| panic!("ca #{idx} ({p2_s} {p1_s} | {raw}) không nằm trong K"));
            assert_eq!(sb.prior, w_prior, "ca #{idx} ({p2_s} {p1_s} | {raw}) prior");
            assert_eq!(sb.case, w_case, "ca #{idx} ({p2_s} {p1_s} | {raw}) case");
            assert_eq!(sb.tone, w_tone, "ca #{idx} ({p2_s} {p1_s} | {raw}) tone");
            assert_eq!(sb.streak, w_streak, "ca #{idx} ({p2_s} {p1_s} | {raw}) streak");
            assert_eq!(sb.c, w_c, "ca #{idx} ({p2_s} {p1_s} | {raw}) C");
            assert_eq!(sb.p, w_p, "ca #{idx} ({p2_s} {p1_s} | {raw}) P");
            assert_eq!(sb.d, w_d, "ca #{idx} ({p2_s} {p1_s} | {raw}) D");
            assert_eq!(sb.decision(), w_dec, "ca #{idx} ({p2_s} {p1_s} | {raw}) Chốt");
        }
    }
}
