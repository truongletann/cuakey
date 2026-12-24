//! Trạng thái của từ đang gõ: nhận từng phím chữ cái, áp luật Telex.

use crate::chars::{self, Mark, TONE_HOI, TONE_HUYEN, TONE_NANG, TONE_NGA, TONE_NONE, TONE_SAC};
use crate::learning::{Coda, ToneKey, ToneObservation, TonePos};
use crate::syllable::{self, Letter};

/// Kết quả kiểm tra cấu trúc của `Word` (tách biệt hoàn toàn khỏi ưu tiên ngôn ngữ Anh/Việt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StructuralOutcome {
    /// Giữ nguyên chuỗi đang hiển thị (Literal/Undo hợp lệ, kéo dài chữ, dựng lại sau Backspace).
    KeepLiteral,
    /// Phải trả về `raw` do sai cấu trúc âm tiết hoặc quy tắc structural Literal/Undo.
    RestoreRaw,
    /// Trạng thái bình thường: nếu có 2 ứng viên hợp lệ thì giao cho `Context` quyết định.
    Normal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ToneEvent {
    key: char,
    /// Số ký tự trong `chs` ngay tại thời điểm phím dấu thanh được tiêu thụ.
    chs_len: usize,
}

#[derive(Clone, Copy, Debug)]
struct Ch {
    l: Letter,
    upper: bool,
    /// Dựng lại từ chữ đang hiện (sau Backspace): giữ nguyên dấu móc, không chuẩn hóa ươ → uơ.
    keep: bool,
}

/// Lý do từ đang ở chế độ Literal (ngừng biến đổi).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lit {
    /// Gõ đúp phím dấu để hủy ("ass" → "as"). Gõ tiếp chữ khác sau đó → từ tiếng Anh
    /// ("err"+"or" → "error"): hết từ thì trả về phím gốc.
    Undo,
    /// Kéo dài chữ ("trờiii"). `gap`: chữ lặp đầu tiên đứng sau phím khác (vd. phím dấu
    /// "her"+"e"); nếu tới hết từ vẫn chỉ thừa 1 chữ thì đó là từ tiếng Anh ("here").
    Elongation { gap: bool },
    /// Dựng lại sau Backspace mà không khớp luật hiện tại: giữ nguyên.
    Restored,
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    /// Đang áp luật Telex bình thường.
    Normal,
    /// Ngừng biến đổi: giữ nguyên phần đã hiện, các phím sau nối thẳng vào.
    /// Dùng cho gõ đúp hủy dấu ("ass" → "as") và kéo dài chữ ("trờiii").
    Literal {
        frozen: String,
        tail: String,
        why: Lit,
    },
    /// Không phải tiếng Việt: hiện đúng các phím đã gõ.
    Raw,
}

#[derive(Clone, Debug)]
pub struct Word {
    chs: Vec<Ch>,
    tone: u8,
    raw: String,
    mode: Mode,
    /// Dựng lại từ chữ đang hiển thị sau Backspace (raw không phải chuỗi phím gốc thật).
    reconstructed: bool,
    /// Số lần phím dấu thanh bị áp dụng/đổi/xóa trong từ hiện tại (>1 loại khỏi ToneProfile).
    tone_changes: u8,
    /// Thông tin phím dấu thanh gần nhất thực sự được tiêu thụ bởi `apply_modifier`.
    tone_info: Option<ToneEvent>,
}

/// Ngoại lệ tương thích cho nhánh `Lit::Undo`: từ tiếng Anh kết thúc bằng phím dấu gõ đúp
/// (`diff` → `dif`, `pass` → `pas`…) cần giữ trả về `raw`.
/// Các từ ngắn ưu tiên tiếng Anh (`is`, `us`, `if`, `of`…) đã tách sang `context.rs`.
const LITERAL_UNDO_ENGLISH: &[&str] = &[
    "diff", "off", "pass", "less", "miss", "boss", "loss", "mass", "mess", "guess", "kiss", "toss",
    "buff", "puff", "staff", "stuff", "cliff", "sniff", "err",
];

/// Chữ đang hiện (đã có dấu) có phải âm tiết tiếng Việt hợp lệ không.
fn valid_display(s: &str) -> bool {
    let mut tone = TONE_NONE;
    let mut letters = Vec::new();
    for c in s.chars() {
        let Some((base, mark, t, _)) = chars::decompose(c) else {
            return false;
        };
        if t != TONE_NONE {
            tone = t;
        }
        letters.push(Letter { base, mark });
    }
    syllable::valid_complete(&letters, tone)
}

fn tone_of(key: char) -> Option<u8> {
    match key {
        's' => Some(TONE_SAC),
        'f' => Some(TONE_HUYEN),
        'r' => Some(TONE_HOI),
        'x' => Some(TONE_NGA),
        'j' => Some(TONE_NANG),
        _ => None,
    }
}

impl Word {
    pub fn new() -> Self {
        Word {
            chs: Vec::new(),
            tone: TONE_NONE,
            raw: String::new(),
            mode: Mode::Normal,
            reconstructed: false,
            tone_changes: 0,
            tone_info: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub(crate) fn is_raw(&self) -> bool {
        self.mode == Mode::Raw
    }

    pub(crate) fn is_literal(&self) -> bool {
        matches!(self.mode, Mode::Literal { .. })
    }

    #[allow(dead_code)]
    pub(crate) fn is_reconstructed(&self) -> bool {
        self.reconstructed
    }

    /// Chữ cái sau khi chuẩn hóa chính tả: vần "ươ" đứng cuối từ (không có phụ âm
    /// cuối, không có i/u theo sau) được viết là "uơ" (thuở, huơ).
    fn normalized(&self) -> Vec<Ch> {
        let mut chs = self.chs.clone();
        let ls: Vec<Letter> = chs.iter().map(|c| c.l).collect();
        if let Some(p) = syllable::parse(&ls) {
            let n = &ls[p.nucleus..p.coda];
            let horn = |l: &Letter, b| l.base == b && l.mark == Mark::Horn;
            // Dựng lại sau Backspace ("đường" xóa còn "đườ") → giữ nguyên.
            let typed_u = chs.get(p.nucleus).is_some_and(|c| !c.keep);
            if n.len() == 2 && p.coda == p.len && horn(&n[0], 'u') && horn(&n[1], 'o') && typed_u {
                chs[p.nucleus].l.mark = Mark::None;
            }
        }
        chs
    }

    fn letters(&self) -> Vec<Letter> {
        self.normalized().iter().map(|c| c.l).collect()
    }

    fn render_normal(&self) -> String {
        let pos = if self.tone == TONE_NONE {
            None
        } else {
            syllable::tone_position(&self.letters())
        };
        self.normalized()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let tone = if Some(i) == pos { self.tone } else { TONE_NONE };
                let ch = chars::compose(c.l.base, c.l.mark, tone);
                if c.upper { chars::to_upper(ch) } else { ch }
            })
            .collect()
    }

    /// Chuỗi đang hiện trên màn hình cho từ này.
    pub fn display(&self) -> String {
        match &self.mode {
            Mode::Normal => self.render_normal(),
            Mode::Literal { frozen, tail, .. } => format!("{frozen}{tail}"),
            Mode::Raw => self.raw.clone(),
        }
    }

    /// Đánh giá thuần cấu trúc ở thời điểm commit (tách khỏi ưu tiên ngôn ngữ Anh/Việt).
    pub(crate) fn structural_outcome(&self) -> StructuralOutcome {
        // Raw dựng lại từ chữ đang hiện (sau Backspace) không phải phím gốc thật: không khôi phục.
        if !self.raw.is_ascii() {
            return StructuralOutcome::KeepLiteral;
        }
        match &self.mode {
            Mode::Raw => StructuralOutcome::RestoreRaw,
            Mode::Literal { tail, why, .. } => {
                if self.display() == self.raw {
                    return StructuralOutcome::KeepLiteral;
                }
                let extra = tail.chars().count();
                let undo_en = LITERAL_UNDO_ENGLISH.contains(&self.raw.to_ascii_lowercase().as_str());
                let restore = match why {
                    // Gõ đúp rồi gõ tiếp:
                    // - ngay sau là phụ âm cuối tiếng Việt (c, m, n, p, t): người dùng chủ động hủy
                    //   dấu, giữ 1 chữ như Telex chuẩn ("tess"+"t" → "test", "xoo"+"ng" → "xoong");
                    // - còn lại (nguyên âm, l, s…) là chữ đôi tiếng Anh ("err"+"or", "off"+"line")
                    //   → trả phím gốc, trừ khi ra chữ Việt hợp lệ.
                    // - phím dấu (s f r x j) gõ thêm lần nữa ngay sau cặp đúp ("errr"+"or",
                    //   "sss"): người dùng dùng luật "gõ đúp phím dấu = 1 chữ" → giữ chữ đang hiện.
                    Lit::Undo => {
                        let mut t = tail.chars().map(|c| c.to_ascii_lowercase());
                        let (undo_key, after) = (t.next(), t.next());
                        let tone_key = undo_key.is_some_and(|k| tone_of(k).is_some());
                        // Phụ âm cuối chỉ tính khi từ kết thúc ngay sau nó ("tess"+"t"); từ ghép
                        // tiếng Anh dài hơn ("pass"+"port", "off"+"topic") là chữ đôi thật.
                        let deliberate = (extra == 2
                            && matches!(after, Some('c' | 'm' | 'n' | 'p' | 't')))
                            || (tone_key && after == undo_key);
                        // Hiện ít hơn phím gõ từ 2 chữ trở lên: đã nuốt cả phím dấu khác trước đó
                        // ("tariff" → "taif"), không phải hủy dấu 1 phím → tiếng Anh.
                        let lost = self.raw.chars().count() - self.display().chars().count();
                        undo_en
                            || lost >= 2
                            || (extra > 1 && !deliberate && !valid_display(&self.display()))
                    }
                    Lit::Elongation { gap: true } => extra == 1,
                    _ => false,
                };
                if restore {
                    StructuralOutcome::RestoreRaw
                } else {
                    StructuralOutcome::KeepLiteral
                }
            }
            Mode::Normal => {
                if self.display() == self.raw {
                    StructuralOutcome::Normal
                } else if !syllable::valid_complete(&self.letters(), self.tone) {
                    StructuralOutcome::RestoreRaw
                } else {
                    StructuralOutcome::Normal
                }
            }
        }
    }

    /// Có đúng hai ứng viên hợp lệ khác nhau (`raw` ASCII thật và kết quả Telex hoàn chỉnh).
    pub(crate) fn has_dual_candidates(&self) -> bool {
        self.mode == Mode::Normal
            && !self.reconstructed
            && self.raw.is_ascii()
            && self.display() != self.raw
            && syllable::valid_complete(&self.letters(), self.tone)
    }

    /// Trích xuất quan sát thứ tự phím dấu thanh so với phụ âm cuối (dùng cho `ToneProfile`).
    /// Bỏ qua ca đổi/xóa thanh (`tone_changes != 1`), ca dựng lại, không có phụ âm cuối hợp lệ.
    #[allow(dead_code)]
    pub(crate) fn tone_observation(&self) -> Option<ToneObservation> {
        if self.mode != Mode::Normal
            || self.reconstructed
            || self.tone == TONE_NONE
            || self.tone_changes != 1
        {
            return None;
        }
        let ev = self.tone_info?;
        let letters = self.letters();
        let p = syllable::parse(&letters)?;
        if p.coda >= p.len {
            return None;
        }
        let coda_str: String = letters[p.coda..].iter().map(|l| l.base).collect();
        let coda = Coda::parse(&coda_str)?;
        let shaped = letters[p.nucleus..p.coda]
            .iter()
            .any(|l| l.mark != Mark::None);
        let pos = if ev.chs_len <= p.coda {
            TonePos::Before
        } else if ev.chs_len >= p.len {
            TonePos::After
        } else {
            TonePos::Inside
        };
        Some(ToneObservation {
            key: ToneKey {
                tone_key: ev.key,
                coda,
                shaped,
            },
            pos,
        })
    }

    /// Chuyển sang hiện phím gốc cho tới hết từ (phím Esc).
    pub fn force_raw(&mut self) {
        self.mode = Mode::Raw;
    }

    /// Dựng lại trạng thái từ chữ đang hiện (sau Backspace).
    pub fn from_display(s: &str) -> Self {
        let mut w = Word::new();
        w.raw = s.to_string();
        w.reconstructed = true;
        for c in s.chars() {
            match chars::decompose(c) {
                Some((base, mark, tone, upper)) => {
                    if tone != TONE_NONE {
                        w.tone = tone;
                    }
                    w.chs.push(Ch {
                        l: Letter { base, mark },
                        upper,
                        keep: true,
                    });
                }
                None => {
                    w.mode = Mode::Raw;
                    return w;
                }
            }
        }
        if w.render_normal() != s {
            w.mode = Mode::Literal {
                frozen: s.to_string(),
                tail: String::new(),
                why: Lit::Restored,
            };
        }
        w
    }

    /// Hủy dấu bằng phím đúp: ngừng biến đổi, phím vừa gõ nối thẳng vào.
    fn freeze(&mut self, key: char) {
        self.freeze_as(key, Lit::Undo);
    }

    fn freeze_as(&mut self, key: char, why: Lit) {
        self.mode = Mode::Literal {
            frozen: self.render_normal(),
            tail: key.to_string(),
            why,
        };
    }

    /// Nhận 1 phím chữ cái (a–z, A–Z).
    pub fn push(&mut self, key: char) {
        let prev_raw = self.raw.chars().last();
        self.raw.push(key);
        let upper = key.is_uppercase();
        let k = key.to_ascii_lowercase();

        // camelCase: chữ hoa ngay sau chữ thường → là code, không bỏ dấu ("errorCode").
        if upper && prev_raw.is_some_and(|p| p.is_lowercase()) && self.raw.is_ascii() {
            self.mode = Mode::Raw;
            return;
        }
        match &mut self.mode {
            Mode::Raw => return,
            Mode::Literal { tail, why, .. } => {
                // Kéo dài chữ chỉ lặp đúng một nguyên âm; gõ chữ khác ("ăa"+"it") là từ khác.
                let repeated = tail.chars().next().map(|c| c.to_ascii_lowercase());
                if matches!(why, Lit::Elongation { .. }) && repeated != Some(k) {
                    self.mode = Mode::Raw;
                    return;
                }
                tail.push(key);
                return;
            }
            Mode::Normal => {}
        }

        let before = (self.chs.clone(), self.tone);
        if !self.apply_modifier(k, key, prev_raw) {
            self.chs.push(Ch {
                l: Letter {
                    base: k,
                    mark: Mark::None,
                },
                upper,
                keep: false,
            });
        }
        if self.mode != Mode::Normal {
            return;
        }

        if self.render_normal() != self.raw && !syllable::valid_prefix(&self.letters(), self.tone) {
            // Kéo dài chữ ("trờiii"): lặp lại nguyên âm cuối.
            // Chỉ nguyên âm không dấu phụ mới kéo dài được ("trờiii"); "ă"+"a" (await),
            // "ơ"+"o" (cowork) là từ khác.
            // Và chỉ sau một âm tiết Việt hoàn chỉnh ("trời"+"ii"); "ưo"+"o" (woo) thì không.
            let before_letters: Vec<Letter> = before.0.iter().map(|c| c.l).collect();
            let elongation = chars::is_vowel(k)
                && before
                    .0
                    .last()
                    .is_some_and(|c| c.l.base == k && c.l.mark == Mark::None)
                && syllable::valid_complete(&before_letters, before.1);
            if elongation {
                let gap = prev_raw.map(|p| p.to_ascii_lowercase()) != Some(k);
                (self.chs, self.tone) = before;
                self.freeze_as(key, Lit::Elongation { gap });
            } else {
                self.mode = Mode::Raw;
            }
        }
    }

    /// Thử dùng phím như phím bỏ dấu. Trả về true nếu phím đã được tiêu thụ.
    fn apply_modifier(&mut self, k: char, key: char, prev_raw: Option<char>) -> bool {
        let consecutive = prev_raw.map(|p| p.to_ascii_lowercase()) == Some(k);
        if let Some(t) = tone_of(k) {
            // Chưa có vần (vd. "qu", "gh"): phím dấu là chữ cái thường ("qus").
            let letters: Vec<Letter> = self.chs.iter().map(|c| c.l).collect();
            if !syllable::parse(&letters).is_some_and(|p| p.coda > p.nucleus) {
                return false;
            }
            if self.tone == t {
                self.tone = TONE_NONE;
                self.tone_info = None;
                self.tone_changes = self.tone_changes.saturating_add(1);
                if consecutive {
                    // "ass" → "as": hủy dấu chủ động.
                    self.freeze(key);
                } else {
                    // Phím dấu lặp không liền nhau ("posts", "tests"): từ tiếng Anh.
                    self.mode = Mode::Raw;
                }
            } else {
                self.tone = t;
                self.tone_info = Some(ToneEvent {
                    key: k,
                    chs_len: self.chs.len(),
                });
                self.tone_changes = self.tone_changes.saturating_add(1);
            }
            return true;
        }

        match k {
            'z' if self.tone != TONE_NONE => {
                self.tone = TONE_NONE;
                self.tone_info = None;
                self.tone_changes = self.tone_changes.saturating_add(1);
                true
            }
            // Mũ chỉ khi gõ liền 2 phím giống nhau (aa → â, ee → ê, oo → ô).
            'a' | 'e' | 'o' if consecutive => self.apply_hat(k, key),
            'd' => self.apply_bar(key),
            'w' => self.apply_horn(key, prev_raw),
            _ => false,
        }
    }

    /// aa → â, ee → ê, oo → ô (hai phím phải gõ liền nhau, không xen phím dấu thanh).
    fn apply_hat(&mut self, k: char, key: char) -> bool {
        let Some(last) = self.chs.last_mut() else {
            return false;
        };
        if last.l.base != k {
            return false;
        }
        if last.l.mark == Mark::Hat {
            last.l.mark = Mark::None;
            self.freeze(key);
        } else {
            last.l.mark = Mark::Hat;
        }
        true
    }

    /// dd → đ (chỉ khi gõ liền ở đầu từ).
    fn apply_bar(&mut self, key: char) -> bool {
        if self.chs.len() != 1 || self.chs[0].l.base != 'd' {
            return false;
        }
        if self.chs[0].l.mark == Mark::Bar {
            self.chs[0].l.mark = Mark::None;
            self.freeze(key);
        } else {
            self.chs[0].l.mark = Mark::Bar;
        }
        true
    }

    /// aw → ă, ow → ơ, uw → ư, uow → ươ (chỉ khi gõ 'w' ngay liền sau nguyên âm).
    /// Gõ 'w' lần nữa ngay sau đó thì hủy dấu (aww → aw, oww → ow, uww → uw, uoww → uow).
    fn apply_horn(&mut self, key: char, prev_raw: Option<char>) -> bool {
        let Some(prev) = prev_raw.map(|p| p.to_ascii_lowercase()) else {
            return false;
        };
        let letters = self.letters();
        let Some(p) = syllable::parse(&letters) else {
            return false;
        };
        let len = self.chs.len();
        if len == 0 || len - 1 < p.nucleus || p.coda != len {
            return false;
        }
        let last = len - 1;
        if prev == 'w' && matches!(self.chs[last].l.mark, Mark::Horn | Mark::Breve) {
            let undo_u = self.chs[last].l.base == 'o'
                && last > p.nucleus
                && self.chs[last - 1].l.base == 'u'
                && self.chs[last - 1].l.mark == Mark::Horn;
            self.chs[last].l.mark = Mark::None;
            if undo_u {
                self.chs[last - 1].l.mark = Mark::None;
            }
            self.freeze(key);
            return true;
        }
        if prev != self.chs[last].l.base || self.chs[last].l.mark != Mark::None {
            return false;
        }
        match self.chs[last].l.base {
            'a' => {
                self.chs[last].l.mark = Mark::Breve;
                true
            }
            'u' => {
                self.chs[last].l.mark = Mark::Horn;
                true
            }
            'o' => {
                self.chs[last].l.mark = Mark::Horn;
                // uow → ươ (khi 'u' thuộc vần, không phải 'qu' trong "quơ").
                if last > p.nucleus
                    && self.chs[last - 1].l.base == 'u'
                    && self.chs[last - 1].l.mark == Mark::None
                {
                    self.chs[last - 1].l.mark = Mark::Horn;
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word_from(keys: &str) -> Word {
        let mut w = Word::new();
        for k in keys.chars() {
            w.push(k);
        }
        w
    }

    #[test]
    fn tone_observation_ba_vi_tri_va_shaped() {
        // Coda 2 ký tự ng: trước / giữa / sau.
        let before = word_from("dduwsng").tone_observation().unwrap();
        assert_eq!(before.key.tone_key, 's');
        assert_eq!(before.key.coda, Coda::Ng);
        assert!(before.key.shaped);
        assert_eq!(before.pos, TonePos::Before);

        let inside = word_from("dduwnsg").tone_observation().unwrap();
        assert_eq!(inside.pos, TonePos::Inside);

        let after = word_from("dduwngs").tone_observation().unwrap();
        assert_eq!(after.pos, TonePos::After);

        // Có dấu phụ vs không dấu phụ.
        let v_before = word_from("Vieejt").tone_observation().unwrap();
        assert_eq!(
            v_before,
            ToneObservation {
                key: ToneKey {
                    tone_key: 'j',
                    coda: Coda::T,
                    shaped: true,
                },
                pos: TonePos::Before,
            }
        );

        let v_after = word_from("vieets").tone_observation().unwrap();
        assert_eq!(
            v_after,
            ToneObservation {
                key: ToneKey {
                    tone_key: 's',
                    coda: Coda::T,
                    shaped: true,
                },
                pos: TonePos::After,
            }
        );

        // Phụ âm đầu 's' không được nhầm thành phím dấu thanh.
        let sang = word_from("sangs").tone_observation().unwrap();
        assert_eq!(
            sang,
            ToneObservation {
                key: ToneKey {
                    tone_key: 's',
                    coda: Coda::Ng,
                    shaped: false,
                },
                pos: TonePos::After,
            }
        );

        // Đổi thanh / xóa thanh / dựng lại bị loại khỏi ToneProfile.
        assert_eq!(word_from("basnf").tone_observation(), None);
        assert_eq!(word_from("asz").tone_observation(), None);
        assert_eq!(Word::from_display("việt").tone_observation(), None);
    }

    #[test]
    fn tach_structural_restore_khoi_language_preference() {
        // "is" và "us" là âm tiết Việt hợp lệ -> structural Normal + dual candidates.
        let is_w = word_from("is");
        assert_eq!(is_w.structural_outcome(), StructuralOutcome::Normal);
        assert!(is_w.has_dual_candidates());

        // "user" là âm tiết không hợp lệ -> structural RestoreRaw.
        let user_w = word_from("user");
        assert_eq!(user_w.structural_outcome(), StructuralOutcome::RestoreRaw);
        assert!(!user_w.has_dual_candidates());

        // "pass" thuộc Literal/Undo English -> structural RestoreRaw.
        let pass_w = word_from("pass");
        assert_eq!(pass_w.structural_outcome(), StructuralOutcome::RestoreRaw);

        // "ass" (hủy dấu chủ động) -> KeepLiteral.
        let ass_w = word_from("ass");
        assert_eq!(ass_w.structural_outcome(), StructuralOutcome::KeepLiteral);
    }
}
