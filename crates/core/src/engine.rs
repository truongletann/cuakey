//! Engine: nhận phím, trả về việc cần làm trên màn hình (xóa N ký tự, gõ chuỗi X).

use std::collections::HashMap;

use crate::context::{BoundaryKind, Context, ContextSnapshot, Decision, Presentation, Provenance};
use crate::learning::LearningStore;
use crate::word::{StructuralOutcome, Word};

/// Việc tầng hệ điều hành cần làm sau mỗi phím.
///
/// Thứ tự thực hiện: gửi `delete` lần Backspace, gõ `insert`, rồi nếu `pass`
/// thì cho phím gốc đi tiếp tới ứng dụng (ngược lại thì nuốt phím gốc).
/// Số ký tự tính theo `char`; mọi chữ tiếng Việt dựng sẵn đều nằm trong BMP
/// nên 1 `char` = 1 đơn vị UTF-16 = 1 lần Backspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub delete: usize,
    /// Đúng `delete` ký tự sẽ bị xóa (ngay trước con trỏ), để tầng app kiểm tra màn hình.
    pub removed: String,
    pub insert: String,
    pub pass: bool,
}

impl Action {
    fn pass() -> Self {
        Action {
            delete: 0,
            removed: String::new(),
            insert: String::new(),
            pass: true,
        }
    }
}

#[derive(Clone, Debug)]
struct PostSpaceCandidate {
    collision_id: u16,
    raw: String,
    vi: String,
    committed: Decision,
    initial: Decision,
    ctx_before: ContextSnapshot,
}

#[derive(Clone, Debug)]
struct PendingFeedback {
    collision_id: u16,
    raw_lower: String,
    prev2: u16,
    prev1: u16,
    choose_raw: bool,
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    word: Word,
    presentation: Presentation,
    shown: String,
    manual_choice: Option<Decision>,
    manual_initial: Option<Decision>,
}

#[derive(Debug)]
pub struct Engine {
    word: Word,
    /// Trạng thái hiển thị tách riêng khỏi trạng thái Telex bên trong `word`.
    presentation: Presentation,
    /// Những gì engine tin là đang hiện trên màn hình cho từ hiện tại.
    shown: String,
    /// Phần chữ đã chốt trên màn hình kể từ khoảng trắng gần nhất (để khớp macro như "@@").
    token: String,
    macros: HashMap<String, String>,
    /// Trạng thái trước mỗi phím của từ hiện tại để Backspace quay lại đúng trạng thái cũ.
    history: Vec<HistoryEntry>,
    /// Bộ quyết định ngữ cảnh Level 2 (prev2, prev1, streak, case, bảng nhị phân tĩnh).
    context: Context,
    /// Kho học cá nhân (`ToneProfile` + trọng số L1/L2/G).
    learning: LearningStore,
    /// Đang trong cụm code (sau `_`, `::`, `://`, `@`…): không bỏ dấu tới khoảng trắng.
    code: bool,
    /// Phím gốc của `token` (để trả cả cụm về nguyên văn khi phát hiện là code).
    token_raw: String,
    /// Cụm vào chế độ code vì có chữ ngay sau dấu chấm ("test.rs", "req.post").
    code_from_dot: bool,
    /// Đang nằm trong cặp backtick `` `...` ``: ưu tiên raw và không học.
    in_backtick: bool,
    /// Từ hiện tại đã bấm Esc: không bung macro.
    escaped: bool,
    /// Lựa chọn thủ công bằng Esc hai chiều cho phiên bản `raw` hiện tại.
    manual_choice: Option<Decision>,
    /// Lựa chọn trước lần bấm Esc đầu tiên (Esc lần 2 quay về ban đầu thì hủy feedback).
    manual_initial: Option<Decision>,
    /// Phản hồi Esc đang chờ chốt ở phím chữ kế tiếp sau Space vật lý.
    pending_feedback: Option<PendingFeedback>,
    /// Từ collision vừa chốt qua đúng một Space vật lý (chỉ dùng cho Esc sau Space trên VerifiedRange).
    post_space: Option<PostSpaceCandidate>,
}

/// Đuôi file / tên miền quen thuộc: "x.<đuôi>" là tên file hoặc địa chỉ, trả cả cụm về phím gốc.
const EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "py", "md", "go", "c", "h", "cpp", "cs", "java", "kt", "rb",
    "php", "css", "scss", "html", "json", "toml", "yaml", "yml", "xml", "txt", "sh", "ps1", "exe",
    "dll", "lock", "sql", "com", "io", "vn", "net", "org", "dev", "app",
];

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// Tính Action đưa màn hình từ `old` sang `new` (giữ phần đầu chung).
fn diff(old: &str, new: &str) -> Action {
    let common = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let removed: String = old.chars().skip(common).collect();
    Action {
        delete: removed.chars().count(),
        removed,
        insert: new.chars().skip(common).collect(),
        pass: false,
    }
}

/// Chuỗi là số nguyên (`1`, `42`) hoặc số thập phân (`2.5`, `3.14`), cho phép bọc bởi dấu mở/đóng.
fn is_numeric_token(s: &str) -> bool {
    let trimmed = s.trim_matches(['(', '[', '{', '"', '\'', ')', ']', '}']);
    if trimmed.is_empty() {
        return false;
    }
    let mut dots = 0usize;
    let mut digits = 0usize;
    let bytes = trimmed.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b.is_ascii_digit() {
            digits += 1;
        } else if b == b'.' && i > 0 && i + 1 < bytes.len() && dots == 0 {
            dots += 1;
        } else {
            return false;
        }
    }
    digits > 0
}

fn is_all_digits(s: &str) -> bool {
    let trimmed = s.trim_start_matches(['(', '[', '{', '"', '\'']);
    !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit())
}

impl Engine {
    pub fn new() -> Self {
        Engine {
            word: Word::new(),
            presentation: Presentation::Vietnamese,
            shown: String::new(),
            token: String::new(),
            macros: HashMap::new(),
            history: Vec::new(),
            context: Context::new(),
            learning: LearningStore::default(),
            code: false,
            token_raw: String::new(),
            code_from_dot: false,
            in_backtick: false,
            escaped: false,
            manual_choice: None,
            manual_initial: None,
            pending_feedback: None,
            post_space: None,
        }
    }

    /// Đặt danh sách gõ tắt: cụm chữ → nội dung bung ra khi gõ Space/Enter/Tab.
    pub fn set_macros(&mut self, macros: HashMap<String, String>) {
        self.macros = macros;
    }

    /// Cập nhật trạng thái Caps Lock từ tầng app để tránh cộng điểm `ALL CAPS` nhầm.
    pub fn set_caps_lock(&mut self, caps_lock: bool) {
        self.context.set_caps_lock(caps_lock);
    }

    /// Bật/tắt việc đọc và ghi hồ sơ cá nhân (`ToneProfile` + trọng số L1/L2/G).
    pub fn set_learning_enabled(&mut self, enabled: bool) {
        self.learning.enabled = enabled;
        if !enabled {
            self.pending_feedback = None;
        }
    }

    /// Xóa toàn bộ dữ liệu học cá nhân hiện có trong RAM.
    pub fn clear_learning(&mut self) {
        self.learning.clear();
        self.pending_feedback = None;
    }

    /// Đặt ngày hiện tại (`YYYY-MM-DD`) do tầng app cung cấp để tính decay 30 ngày.
    pub fn set_today_ymd(&mut self, ymd: &str) {
        self.learning.set_today_ymd(ymd);
    }

    /// Đọc dữ liệu học cục bộ từ nội dung file `learn.tsv`.
    pub fn load_learning_tsv(&mut self, text: &str, today_ymd: &str) {
        self.learning.set_today_ymd(today_ymd);
        if let Some(lex) = self.context.lexicon() {
            self.learning.load_tsv(text, lex);
        }
    }

    /// Xuất dữ liệu học cục bộ ra định dạng `learn.tsv` (None nếu học tắt hoặc header phiên bản mới hơn).
    pub fn export_learning_tsv(&self) -> Option<String> {
        let lex = self.context.lexicon()?;
        self.learning.export_tsv(lex)
    }

    /// Trả về `true` nếu hồ sơ học có thay đổi cần lưu xuống đĩa (và xóa cờ dirty).
    pub fn take_learning_dirty(&mut self) -> bool {
        self.learning.take_dirty()
    }

    /// Xóa bộ đệm (click chuột, phím điều hướng, phím tắt...).
    pub fn reset(&mut self) {
        self.end_word();
        self.context.reset();
        self.token.clear();
        self.token_raw.clear();
        self.code = false;
        self.code_from_dot = false;
        self.in_backtick = false;
        self.pending_feedback = None;
        self.post_space = None;
    }

    /// Xem trước cặp `(chuỗi_cần_thay, chuỗi_thay_thế)` (kèm đúng 1 Space cuối) nếu đủ điều kiện
    /// Esc sau Space. Không thay đổi trạng thái cho tới khi tầng app xác minh và gọi
    /// [`Engine::apply_post_space_flip`].
    pub fn peek_post_space_flip(&self) -> Option<(String, String)> {
        if !self.word.is_empty() {
            return None;
        }
        let ps = self.post_space.as_ref()?;
        let (cur, next) = match ps.committed {
            Decision::Vietnamese => (&ps.vi, &ps.raw),
            Decision::Raw => (&ps.raw, &ps.vi),
        };
        Some((format!("{cur} "), format!("{next} ")))
    }

    /// Xác nhận Esc sau Space đã được áp dụng thành công trên control đã xác minh (`VerifiedRange`):
    /// cập nhật lại ngữ cảnh đúng một lần và tạo/hủy `PendingFeedback`.
    pub fn apply_post_space_flip(&mut self) -> bool {
        let Some(mut ps) = self.post_space.take() else {
            return false;
        };
        let next = match ps.committed {
            Decision::Vietnamese => Decision::Raw,
            Decision::Raw => Decision::Vietnamese,
        };
        ps.committed = next;
        let new_word = match next {
            Decision::Raw => ps.raw.clone(),
            Decision::Vietnamese => ps.vi.clone(),
        };
        self.context.restore_snapshot(ps.ctx_before);
        self.context
            .record_word(&new_word, Provenance::ExplicitUser, true);
        if next != ps.initial {
            self.pending_feedback = Some(PendingFeedback {
                collision_id: ps.collision_id,
                raw_lower: ps.raw.to_ascii_lowercase(),
                prev2: ps.ctx_before.prev2,
                prev1: ps.ctx_before.prev1,
                choose_raw: next == Decision::Raw,
            });
        } else {
            self.pending_feedback = None;
        }
        self.post_space = Some(ps);
        true
    }

    /// Hủy quyền Esc sau Space (khi xác minh bị từ chối nhưng chưa sửa màn hình).
    pub fn discard_post_space(&mut self) {
        self.post_space = None;
    }

    fn end_word(&mut self) {
        self.word = Word::new();
        self.presentation = Presentation::Vietnamese;
        self.shown.clear();
        self.history.clear();
        self.escaped = false;
        self.manual_choice = None;
        self.manual_initial = None;
    }

    /// Chuỗi đang hiện của từ hiện tại (dùng cho chế độ --debug).
    pub fn current(&self) -> &str {
        &self.shown
    }

    /// Phím ký tự in được. Ký tự không phải chữ cái (Space, Enter, Tab, số, dấu câu)
    /// kết thúc từ hiện tại.
    pub fn press(&mut self, c: char) -> Action {
        self.press_with_boundary(c, BoundaryKind::from_char(c))
    }

    /// Điểm vào nhận thêm loại ranh giới tường minh từ tầng ứng dụng (tránh giả định Unknown là Space).
    pub fn press_with_boundary(&mut self, c: char, boundary: BoundaryKind) -> Action {
        if !c.is_ascii_alphabetic() {
            return self.commit(c, boundary);
        }
        // Bất kỳ phím chữ mới nào đều làm hết hạn quyền Esc sau Space của từ trước.
        self.post_space = None;
        // Chốt phản hồi Esc đang chờ khi người dùng bắt đầu gõ từ mới sau Space.
        if self.word.is_empty()
            && let Some(fb) = self.pending_feedback.take()
            && let Some(lex) = self.context.lexicon()
        {
            self.learning.apply_feedback(
                lex,
                fb.prev2,
                fb.prev1,
                fb.collision_id,
                &fb.raw_lower,
                fb.choose_raw,
            );
        }
        // Chữ ngay sau dấu chấm không có khoảng trắng ("test.rs", "req.post"): phần sau là code.
        if !self.code && self.word.is_empty() && self.token.ends_with('.') {
            self.code = true;
            self.code_from_dot = true;
        }
        if (self.code || self.in_backtick) && self.word.is_empty() {
            self.word.force_raw();
        }
        self.history.push(HistoryEntry {
            word: self.word.clone(),
            presentation: self.presentation,
            shown: self.shown.clone(),
            manual_choice: self.manual_choice,
            manual_initial: self.manual_initial,
        });
        // Phím chữ mới làm đổi raw: hủy lựa chọn hai chiều của raw cũ, tính lại từ Word thật.
        self.manual_choice = None;
        self.manual_initial = None;
        self.word.push(c);
        let new = if self.code || self.in_backtick || self.word.is_raw() {
            self.presentation = Presentation::ConfirmedRaw;
            self.word.raw().to_string()
        } else {
            let disp = self.word.display();
            let disp_differs = disp != self.word.raw();
            self.presentation = self.context.preview(
                self.word.raw(),
                disp_differs,
                false,
                self.word.is_literal(),
                || self.word.has_dual_candidates(),
                || self.word.tone_observation(),
                &self.learning,
                self.presentation,
            );
            match self.presentation {
                Presentation::Vietnamese => disp,
                Presentation::DeferredRaw | Presentation::ConfirmedRaw => {
                    self.word.raw().to_string()
                }
            }
        };
        let mut expected = self.shown.clone();
        expected.push(c);
        let action = if new == expected {
            Action::pass()
        } else {
            diff(&self.shown, &new)
        };
        self.shown = new;
        action
    }

    /// Kết thúc từ: khôi phục tiếng Anh / chấm điểm ngữ cảnh, bung macro nếu cần, rồi cho phím đi.
    fn commit(&mut self, c: char, boundary: BoundaryKind) -> Action {
        // Gặp ký tự không phải chữ cái khi đang có phản hồi chờ hoặc quyền Esc sau Space -> hủy.
        self.pending_feedback = None;
        self.post_space = None;
        let ctx_before = self.context.snapshot();
        let prev2_before = ctx_before.prev2;
        let prev1_before = ctx_before.prev1;
        let raw = self.word.raw().to_string();
        let has_word = !self.word.is_empty();
        let leading = self.token.is_empty() && self.shown.is_empty();
        // Dấu hiệu code dính liền chữ (không có trong cách viết tiếng Việt):
        // snake_case, "\", email/handle "@", "#tag"/"$var"/"--flag" đầu cụm, đường dẫn bắt đầu
        // bằng "/" hoặc có từ 2 dấu "/" (giữ "anh/chị"), Rust "::", URL "://".
        let code_mark = c == '_'
            || c == '\\'
            || c == '@'
            || (matches!(c, '#' | '$') && leading)
            || (c == '-' && self.token == "-" && self.shown.is_empty())
            || (c == '/' && (leading || self.token.contains('/')))
            || (matches!(c, ':' | '/') && self.shown.is_empty() && self.token.ends_with(':'));
        let entering_code = code_mark && !self.code;
        let word_display = self.word.display();
        let changed = raw.is_ascii() && word_display != raw;
        let tone_obs = self.word.tone_observation();

        // Tách kiểm tra cấu trúc khỏi quyết định ngôn ngữ Level 2.
        let mut is_collision = false;
        let provenance;
        let structural_or_lang_raw = if self.code || self.in_backtick || code_mark {
            provenance = Provenance::ProtectedLiteral;
            true
        } else if let Some(chosen) = self.manual_choice {
            is_collision = self
                .context
                .lexicon()
                .and_then(|l| l.lookup_collision(&raw))
                .is_some();
            provenance = Provenance::ExplicitUser;
            chosen == Decision::Raw
        } else if self.escaped {
            provenance = Provenance::ExplicitUser;
            false
        } else {
            match self.word.structural_outcome() {
                StructuralOutcome::RestoreRaw => {
                    provenance = Provenance::Unknown;
                    true
                }
                StructuralOutcome::KeepLiteral => {
                    provenance = if self.word.is_reconstructed() {
                        Provenance::Reconstructed
                    } else {
                        Provenance::ProtectedLiteral
                    };
                    false
                }
                StructuralOutcome::Normal => {
                    if self.word.has_dual_candidates() {
                        let (dec, in_k) = self.context.decide_commit(&raw, tone_obs, &self.learning);
                        is_collision = in_k;
                        provenance = if in_k {
                            Provenance::ContextPrediction
                        } else {
                            Provenance::UnambiguousTelex
                        };
                        dec == Decision::Raw
                    } else {
                        provenance = if self.word.is_reconstructed() {
                            Provenance::Reconstructed
                        } else {
                            Provenance::Unknown
                        };
                        false
                    }
                }
            }
        };

        // Dấu nháy đơn sau từ: từ rút gọn tiếng Anh ("isn't", "hasn't").
        let restore_word = structural_or_lang_raw || ((code_mark || c == '\'') && changed);

        // Kết thúc cụm "x.<đuôi file/tên miền>": trả cả cụm về phím gốc ("test.rs", "test.rs,", "test.rs)").
        let ext_boundary = c.is_whitespace()
            || matches!(
                c,
                ',' | '.' | ')' | ']' | '}' | ';' | ':' | '!' | '?' | '"' | '\''
            );
        let ext = self.code_from_dot
            && ext_boundary
            && EXTENSIONS.contains(&raw.to_ascii_lowercase().as_str());
        let restore_token =
            (entering_code || ext) && self.token != self.token_raw && self.token_raw.is_ascii();

        let word = if restore_word || ext {
            raw.clone()
        } else {
            word_display.clone()
        };
        let prefix = if restore_token {
            &self.token_raw
        } else {
            &self.token
        };
        let full = format!("{prefix}{word}");
        let on_screen = format!("{}{}", self.token, self.shown);

        let macro_eligible =
            matches!(boundary, BoundaryKind::PhysicalSpace | BoundaryKind::OtherWhitespace)
                && !self.escaped;
        let mut macro_expanded = false;
        let action = match self.macros.get(&full) {
            Some(expansion) if macro_eligible => {
                macro_expanded = true;
                Action {
                    delete: on_screen.chars().count(),
                    removed: on_screen,
                    insert: expansion.clone(),
                    pass: true,
                }
            }
            _ if restore_token || full != on_screen => {
                let mut a = diff(&on_screen, &full);
                a.pass = true;
                a
            }
            _ => Action::pass(),
        };

        let was_protected =
            self.code || self.in_backtick || code_mark || ext || macro_expanded || self.escaped;
        let decimal_dot = c == '.' && !has_word && is_all_digits(&self.token);

        // Cập nhật ngữ cảnh trái, ToneProfile và PendingFeedback.
        if macro_expanded || ext || self.code || self.in_backtick || code_mark {
            self.context.record_protected();
        } else if has_word {
            // Lưu ứng viên ngắn hạn cho Esc sau đúng một Space vật lý (chỉ cho VerifiedRange).
            if boundary == BoundaryKind::PhysicalSpace
                && !self.word.is_reconstructed()
                && self.word.has_dual_candidates()
                && let Some(coll) = self
                    .context
                    .lexicon()
                    .and_then(|l| l.lookup_collision(&raw))
            {
                let committed = if restore_word {
                    Decision::Raw
                } else {
                    Decision::Vietnamese
                };
                let initial = self.manual_initial.unwrap_or(committed);
                self.post_space = Some(PostSpaceCandidate {
                    collision_id: coll.id,
                    raw: raw.clone(),
                    vi: word_display,
                    committed,
                    initial,
                    ctx_before,
                });
            }
            // Tạo PendingFeedback nếu Esc hai chiều thực sự đổi lựa chọn qua Space vật lý.
            if boundary == BoundaryKind::PhysicalSpace
                && let (Some(chosen), Some(initial)) = (self.manual_choice, self.manual_initial)
                && chosen != initial
                && let Some(coll) = self
                    .context
                    .lexicon()
                    .and_then(|l| l.lookup_collision(&raw))
            {
                self.pending_feedback = Some(PendingFeedback {
                    collision_id: coll.id,
                    raw_lower: raw.to_ascii_lowercase(),
                    prev2: prev2_before,
                    prev1: prev1_before,
                    choose_raw: chosen == Decision::Raw,
                });
            }
            // Học ToneProfile chỉ từ âm tiết Việt không mơ hồ, không collision, không Esc/bypass/macro.
            if !was_protected
                && !is_collision
                && provenance == Provenance::UnambiguousTelex
                && !restore_word
                && let Some(obs) = tone_obs
            {
                self.learning.record_tone(obs);
            }
            self.context.record_word(&word, provenance, is_collision);
        } else if c.is_whitespace() && is_numeric_token(&self.token) {
            self.context.record_number();
        }

        // Backtick mở/đóng cụm mã.
        if c == '`' {
            self.in_backtick = !self.in_backtick;
            self.context.record_protected();
        }

        // Ranh giới kết câu / xuống dòng / Tab xóa cửa sổ ngữ cảnh (trừ dấu '.' trong số thập phân 2.5).
        if matches!(boundary, BoundaryKind::OtherWhitespace)
            || (matches!(c, '.' | '!' | '?') && !decimal_dot)
        {
            self.context.on_sentence_end();
            if matches!(c, '\n' | '\r') {
                self.in_backtick = false;
            }
        }

        self.end_word();
        self.code |= code_mark;
        if c.is_whitespace() {
            self.token.clear();
            self.token_raw.clear();
            self.code = false;
            self.code_from_dot = false;
        } else {
            self.token = full;
            self.token.push(c);
            if restore_token {
                self.token_raw = self.token.clone();
            } else {
                self.token_raw.push_str(&raw);
                self.token_raw.push(c);
            }
        }
        action
    }

    pub fn backspace(&mut self) -> Action {
        self.pending_feedback = None;
        self.post_space = None;
        if self.shown.pop().is_some() {
            match self.history.iter().rposition(|h| h.shown == self.shown) {
                Some(i) => {
                    let h = self.history[i].clone();
                    self.word = h.word;
                    self.presentation = h.presentation;
                    self.manual_choice = h.manual_choice;
                    self.manual_initial = h.manual_initial;
                    self.history.truncate(i);
                }
                None => {
                    self.word = Word::from_display(&self.shown);
                    self.presentation = if self.word.is_raw() {
                        Presentation::ConfirmedRaw
                    } else {
                        Presentation::Vietnamese
                    };
                    self.manual_choice = None;
                    self.manual_initial = None;
                    self.history.clear();
                }
            }
        } else {
            self.token.pop();
            // Không biết chắc phím gốc của ký tự vừa xóa: coi phần còn lại đúng như đang hiện.
            self.token_raw = self.token.clone();
            // Backspace xuyên ranh giới: hủy cửa sổ ngữ cảnh vì không còn chắc chắn.
            self.context.reset();
        }
        Action::pass()
    }

    /// Esc trong từ (Spec 2.2):
    /// - Từ collision trong K (2 ứng viên hợp lệ): lật hai chiều `raw ↔ vi`, ghim tới commit,
    ///   Esc lần hai trả về ban đầu và hủy feedback. Nuốt phím Esc (`pass = false`).
    /// - Từ một ứng viên đã biến đổi (`vieetj` → `việt`): khôi phục raw truyền thống, nuốt Esc.
    /// - Không có gì để lật (`dc`): vẫn chặn macro, trả `pass = true` cho app.
    pub fn escape(&mut self) -> Action {
        if self.word.is_empty() {
            return Action::pass();
        }
        let raw = self.word.raw().to_string();
        let dual_in_k = !self.code
            && !self.in_backtick
            && self.word.has_dual_candidates()
            && self
                .context
                .lexicon()
                .and_then(|l| l.lookup_collision(&raw))
                .is_some();

        if dual_in_k {
            let cur = if self.shown == raw {
                Decision::Raw
            } else {
                Decision::Vietnamese
            };
            let next = match cur {
                Decision::Raw => Decision::Vietnamese,
                Decision::Vietnamese => Decision::Raw,
            };
            if self.manual_initial.is_none() {
                self.manual_initial = Some(cur);
            }
            self.manual_choice = Some(next);
            self.escaped = true;
            let target = match next {
                Decision::Raw => raw,
                Decision::Vietnamese => self.word.display(),
            };
            let mut a = diff(&self.shown, &target);
            a.pass = false;
            self.presentation = match next {
                Decision::Raw => Presentation::DeferredRaw,
                Decision::Vietnamese => Presentation::Vietnamese,
            };
            self.shown = target;
            return a;
        }

        if self.shown != raw {
            let mut a = diff(&self.shown, &raw);
            a.pass = false;
            self.escaped = true;
            self.word.force_raw();
            self.presentation = Presentation::ConfirmedRaw;
            self.shown = raw;
            return a;
        }

        // Không có thay đổi trên màn hình: chặn macro nhưng vẫn cho phím Esc đi tới app.
        self.escaped = true;
        Action::pass()
    }

    #[cfg(test)]
    pub(crate) fn en_streak_for_test(&self) -> u8 {
        self.context.en_streak()
    }

    #[cfg(test)]
    pub(crate) fn tone_counters_for_test(
        &self,
        key: crate::learning::ToneKey,
    ) -> Option<crate::learning::ToneCounters> {
        self.learning.tone.get_counters(key)
    }
}

#[cfg(test)]
mod p2_tests {
    use super::*;
    use crate::learning::{Coda, ToneKey};

    fn replay(e: &mut Engine, keys: &str) -> String {
        let mut screen: Vec<char> = Vec::new();
        for k in keys.chars() {
            let a = match k {
                '<' => e.backspace(),
                '~' => e.escape(),
                c => e.press(c),
            };
            for _ in 0..a.delete {
                screen.pop();
            }
            screen.extend(a.insert.chars());
            if a.pass {
                match k {
                    '<' => {
                        screen.pop();
                    }
                    '~' => {}
                    c => screen.push(c),
                }
            }
        }
        screen.into_iter().collect()
    }

    #[test]
    fn khong_tang_streak_gia_voi_teencode_va_ticker() {
        for phrase in [
            "haha oke ",
            "ae ",
            "BTC XAUUSD ",
            "kkk ok ",
        ] {
            let mut e = Engine::new();
            let _ = replay(&mut e, phrase);
            assert!(
                e.en_streak_for_test() < 2,
                "{phrase:?} tạo streak giả = {}",
                e.en_streak_for_test()
            );
        }
        // Cụm 2 từ StrongEn thật mới cho streak = 2 -> điểm +1, vẫn không lật "cos" (-3).
        let mut e = Engine::new();
        let out = replay(&mut e, "source code cos ");
        assert_eq!(out, "source code có ");
    }

    #[test]
    fn tone_profile_tu_hoc_tu_am_tiet_viet_ro_rang() {
        let mut e = Engine::new();
        let _ = replay(&mut e, "vieets raats quyeets Vieejt ");
        let st_shaped = e
            .tone_counters_for_test(ToneKey {
                tone_key: 's',
                coda: Coda::T,
                shaped: true,
            })
            .unwrap();
        assert_eq!((st_shaped.before, st_shaped.inside, st_shaped.after), (0, 0, 3));
        let jt_shaped = e
            .tone_counters_for_test(ToneKey {
                tone_key: 'j',
                coda: Coda::T,
                shaped: true,
            })
            .unwrap();
        assert_eq!((jt_shaped.before, jt_shaped.inside, jt_shaped.after), (1, 0, 0));
        // Nhóm không dấu phụ (shaped=false) không nhận mẫu từ vieets/raats/quyeets.
        assert!(
            e.tone_counters_for_test(ToneKey {
                tone_key: 's',
                coda: Coda::T,
                shaped: false,
            })
            .is_none()
        );
    }

    #[test]
    fn p2_commit_fixtures_va_test_rs_dau_cau() {
        let cases: &[(&str, &str)] = &[
            ("cais bug as ", "cái bug á "),
            ("cast as int ", "cast as int "),
            ("tooi cos ", "tôi có "),
            ("source code cos ", "source code có "),
            ("hafm cos ", "hàm cos "),
            ("dungf Rust ddeer ", "dùng Rust để "),
            ("ruts tieenf ", "rút tiền "),
            ("mua 1 list xawng ", "mua 1 lít xăng "),
            ("taoj 1 list mowis ", "tạo 1 list mới "),
            ("mua 2.5 list ", "mua 2.5 lít "),
            ("mua mootj list ", "mua một lít "),
            ("taoj mootj list ", "tạo một list "),
            ("banhs test ", "bánh tét "),
            ("chayj \"test\" ", "chạy \"test\" "),
            ("hafm (cos) ", "hàm (cos) "),
            ("chaau As ", "châu Á "),
            ("owr US ", "ở US "),
            ("bes us ", "bé ú "),
            ("is ", "is "),
            ("test.rs, ", "test.rs, "),
            ("test.rs) ", "test.rs) "),
            ("cos.rs, ", "cos.rs, "),
            ("cos.rs) ", "cos.rs) "),
            ("anh/chij ", "anh/chị "),
            // Bảo vệ tiếng Việt cho nhóm collision đặc biệt.
            ("khoong queen ", "không quên "),
            ("carm own ", "cảm ơn "),
            ("binary tree ", "binary tree "),
            ("my own ", "my own "),
            ("xin visa ", "xin visa "),
            ("troomj visa ", "trộm vía "),
            ("ddinhj nghiax char ", "định nghĩa char "),
            // Backtick ưu tiên raw.
            ("dungf `as` ", "dùng `as` "),
        ];
        for &(keys, want) in cases {
            let mut e = Engine::new();
            let got = replay(&mut e, keys);
            assert_eq!(got, want, "phím: {keys:?}");
        }
    }

    /// Ghi lại toàn bộ chuỗi màn hình sau từng phím để kiểm tra không nhấp nháy dấu ở P3.
    fn trace_steps(keys: &str) -> Vec<String> {
        let mut e = Engine::new();
        let mut screen: Vec<char> = Vec::new();
        let mut steps = Vec::new();
        for k in keys.chars() {
            let a = match k {
                '<' => e.backspace(),
                '~' => e.escape(),
                c => e.press(c),
            };
            let tail: String = screen
                .iter()
                .rev()
                .take(a.delete)
                .copied()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            assert_eq!(tail, a.removed, "removed không khớp màn hình ở phím {k:?}");
            for _ in 0..a.delete {
                screen.pop();
            }
            screen.extend(a.insert.chars());
            if a.pass {
                match k {
                    '<' => {
                        screen.pop();
                    }
                    '~' => {}
                    c => screen.push(c),
                }
            }
            steps.push(screen.iter().collect());
        }
        steps
    }

    #[test]
    fn p3_trace_tung_ky_tu_khong_nhap_nhay() {
        // create user: u -> us -> use -> user (không nháy ú / úe / ủe).
        let s = trace_steps("create user ");
        let tail: Vec<&str> = s[7..].iter().map(String::as_str).collect();
        assert_eq!(
            tail,
            vec![
                "create u",
                "create us",
                "create use",
                "create user",
                "create user ",
            ]
        );

        // await async: a -> as -> asy -> asyn -> async.
        let s = trace_steps("await async ");
        let tail: Vec<&str> = s[6..].iter().map(String::as_str).collect();
        assert_eq!(
            tail,
            vec![
                "await a",
                "await as",
                "await asy",
                "await asyn",
                "await async",
                "await async ",
            ]
        );

        // await as<Space>: bỏ hint khi commit -> trở về "await á ".
        let s = trace_steps("await as ");
        assert_eq!(s[s.len() - 2], "await as");
        assert_eq!(s[s.len() - 1], "await á ");

        // is<Space>: không hiện "í", không gửi xóa ở Space.
        let s = trace_steps("is ");
        assert_eq!(s, vec!["i", "is", "is "]);
        let mut e = Engine::new();
        e.press('i');
        e.press('s');
        let a_space = e.press(' ');
        assert_eq!((a_space.delete, a_space.insert.as_str(), a_space.pass), (0, "", true));

        // tooi cos: có dấu ngay khi gõ 's'.
        let s = trace_steps("tooi cos ");
        assert_eq!(s[s.len() - 2], "tôi có");
        assert_eq!(s[s.len() - 1], "tôi có ");

        // hafm cos: giữ raw ngay khi gõ 's'.
        let s = trace_steps("hafm cos ");
        assert_eq!(s[s.len() - 2], "hàm cos");
        assert_eq!(s[s.len() - 1], "hàm cos ");

        // bes us: cụm mạnh |C|=8 bỏ qua PreferRaw -> hiện "ú" ngay khi gõ 's'.
        let s = trace_steps("bes us ");
        assert_eq!(s[s.len() - 2], "bé ú");
        assert_eq!(s[s.len() - 1], "bé ú ");

        // Backspace theo ký tự đang hiển thị:
        assert_eq!(trace_steps("as<").last().unwrap(), "");
        assert_eq!(trace_steps("cast as<").last().unwrap(), "cast a");
        assert_eq!(trace_steps("use< ").last().unwrap(), "us ");
    }
}
