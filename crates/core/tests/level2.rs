//! Bộ kiểm thử tích hợp Level 2 (P2–P4):
//! - Toàn bộ 31 chuỗi phím Spec 4.1 (bao gồm kiểm tra `Action.removed`).
//! - Học L1/L2, Esc hai chiều (lật 1 lần, 2 lần, nuốt phím), quên sau 30 ngày, tắt học, TSV.

use std::collections::HashMap;

use cua_core::{Action, Config, Engine};

fn apply(screen: &mut Vec<char>, a: &Action, k: char) {
    let tail: String = screen
        .iter()
        .rev()
        .take(a.delete)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert_eq!(
        tail, a.removed,
        "Action.removed không khớp màn hình (tail={tail:?}, removed={:?}) ở phím {k:?}",
        a.removed
    );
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

fn replay(e: &mut Engine, keys: &str) -> String {
    let mut screen: Vec<char> = Vec::new();
    for k in keys.chars() {
        let a = match k {
            '<' => e.backspace(),
            '~' => e.escape(),
            c => e.press(c),
        };
        apply(&mut screen, &a, k);
    }
    screen.into_iter().collect()
}

#[test]
fn ba_muoi_mot_chuoi_phim_spec_4_1() {
    let vectors: &[(&str, &str)] = &[
        ("cais bug as ", "cái bug á "),
        ("cast as int ", "cast as int "),
        ("tooi cos ", "tôi có "),
        ("source code cos ", "source code có "),
        ("hafm cos ", "hàm cos "),
        ("dungf Rust ddeer ", "dùng Rust để "),
        ("ruts tieenf ", "rút tiền "),
        ("rust~ tieenf ", "rút tiền "),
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
        ("create user ", "create user "),
        ("await async ", "await async "),
        ("use< ", "us "),
        ("as<", ""),
        ("cast as<", "cast a"),
        ("this~~ a", "thí a"),
        ("this~ a", "this a"),
        ("test.rs, ", "test.rs, "),
        ("test.rs) ", "test.rs) "),
        ("anh/chij ", "anh/chị "),
        ("vieetj~s ", "vieetjs "),
    ];
    assert_eq!(vectors.len(), 31);
    for &(keys, want) in vectors {
        let mut e = Engine::new();
        let got = replay(&mut e, keys);
        assert_eq!(got, want, "phím: {keys:?}");
    }
}

#[test]
fn cum_vai_o_ra_tieng_viet_con_of_van_giu_tieng_anh() {
    for &(keys, want) in &[
        ("cay vaix of ", "cay vãi ò "),
        ("vaix of ", "vãi ò "),
        ("Vaix of ", "Vãi ò "),
        ("out of ", "out of "),
        ("of ", "of "),
    ] {
        let mut e = Engine::new();
        assert_eq!(replay(&mut e, keys), want, "phím: {keys:?}");
    }
}

#[test]
fn esc_nuot_phim_khi_lat_va_cho_di_khi_khong_doi() {
    // Esc hai chiều trên collision trong K: nuốt Esc (`pass = false`).
    let mut e = Engine::new();
    for c in "this".chars() {
        e.press(c);
    }
    let a1 = e.escape();
    assert!(!a1.pass);
    assert_eq!((a1.removed.as_str(), a1.insert.as_str()), ("í", "is"));
    let a2 = e.escape();
    assert!(!a2.pass);
    assert_eq!((a2.removed.as_str(), a2.insert.as_str()), ("is", "í"));

    // Esc một ứng viên đã biến đổi ("vieetj" -> "việt"): nuốt Esc (`pass = false`).
    let mut e = Engine::new();
    for c in "vieetj".chars() {
        e.press(c);
    }
    let a = e.escape();
    assert!(!a.pass);
    assert_eq!(a.insert, "eetj");

    // Esc khi không có gì đổi ("dc"): cho Esc đi tới app (`pass = true`) và vẫn chặn macro.
    let mut e = Engine::new();
    e.set_macros(HashMap::from([("dc".into(), "được".into())]));
    e.press('d');
    e.press('c');
    let a = e.escape();
    assert!(a.pass && a.delete == 0 && a.insert.is_empty());
    let sp = e.press(' ');
    assert_eq!((sp.delete, sp.insert.as_str(), sp.pass), (0, "", true));
}

#[test]
fn hoc_l1_esc_hai_chieu_va_khoi_dong_lai() {
    let mut e = Engine::new();
    e.set_today_ymd("2026-12-25");

    // Ban đầu "chonj this " -> "chọn thí ".
    assert_eq!(replay(&mut e, "chonj this "), "chọn thí ");
    e.reset();

    // Lật bằng Esc rồi gõ tiếp 'a' -> chốt L1("chọn", "this") = +2.
    assert_eq!(replay(&mut e, "chonj this~ a"), "chọn this a");
    assert!(e.take_learning_dirty());
    e.reset();

    // Lần sau tự chốt "chọn this " không cần Esc.
    assert_eq!(replay(&mut e, "chonj this "), "chọn this ");

    // Xuất TSV và nạp vào Engine mới (giả lập khởi động lại).
    let tsv = e.export_learning_tsv().expect("xuất TSV");
    assert!(tsv.contains("L1\tchọn\tthis\t2\t1\t0\t2026-12-25"));

    let mut e2 = Engine::new();
    e2.load_learning_tsv(&tsv, "2026-12-25");
    assert_eq!(replay(&mut e2, "chonj this "), "chọn this ");

    // Sau 60 ngày không phản hồi: weight +2 decay 2 bước -> 0 -> quay về mặc định "chọn thí ".
    let mut e3 = Engine::new();
    e3.load_learning_tsv(&tsv, "2027-02-23");
    assert_eq!(replay(&mut e3, "chonj this "), "chọn thí ");
}

#[test]
fn esc_hai_lan_va_thieu_context_khong_hoc() {
    let mut e = Engine::new();
    e.set_today_ymd("2026-12-25");
    // Esc hai lần đảo về ban đầu -> hủy feedback.
    assert_eq!(replay(&mut e, "chonj this~~ a"), "chọn thí a");
    let tsv = e.export_learning_tsv().unwrap();
    assert!(!tsv.contains("L1\t"));

    // Đầu câu thiếu context trái -> không ghi L1.
    e.reset();
    assert_eq!(replay(&mut e, "this~ a"), "this a");
    let tsv = e.export_learning_tsv().unwrap();
    assert!(!tsv.contains("L1\t"));
}

#[test]
fn hoc_l2_khong_lan_giua_hai_prev2() {
    let mut e = Engine::new();
    e.set_today_ymd("2026-12-25");

    // "một" thuộc GenericLeft -> học trên ("xem", "một", "this") tạo L2, không lan sang ("đọc", "một", "this").
    assert_eq!(replay(&mut e, "xem mootj this~ a"), "xem một this a");
    e.reset();
    assert_eq!(replay(&mut e, "xem mootj this "), "xem một this ");
    e.reset();
    assert_eq!(replay(&mut e, "ddocj mootj this "), "đọc một thí ");

    let tsv = e.export_learning_tsv().unwrap();
    assert!(tsv.contains("L2\txem\tmột\tthis\t2\t1\t0\t2026-12-25"));
}

#[test]
fn tat_hoc_bo_qua_ca_doc_lan_ghi() {
    let mut e = Engine::new();
    e.set_today_ymd("2026-12-25");
    assert_eq!(replay(&mut e, "chonj this~ a"), "chọn this a");
    e.reset();
    assert_eq!(replay(&mut e, "chonj this "), "chọn this ");

    // Tắt học -> bỏ qua trọng số đã học và không xuất TSV.
    e.set_learning_enabled(false);
    e.reset();
    assert_eq!(replay(&mut e, "chonj this "), "chọn thí ");
    assert_eq!(e.export_learning_tsv(), None);

    // Config TOML hỗ trợ [learning] enabled = "false".
    let cfg = Config::parse("[learning]\nenabled = \"false\"\n").unwrap();
    assert!(!cfg.learning);
    assert!(Config::parse("").unwrap().learning);
}

#[test]
fn esc_sau_space_tren_verified_range_va_het_han() {
    use cua_core::BoundaryKind;

    // 1. "chonj this " -> chốt "chọn thí ", peek trả về ("thí ", "this ").
    let mut e = Engine::new();
    e.set_today_ymd("2026-12-25");
    assert_eq!(replay(&mut e, "chonj this "), "chọn thí ");
    assert_eq!(
        e.peek_post_space_flip(),
        Some(("thí ".into(), "this ".into()))
    );

    // 2. Xác nhận áp dụng trên VerifiedRange -> lật sang "this ", tạo PendingFeedback.
    assert!(e.apply_post_space_flip());
    // Lật lần hai quay về ban đầu ("thí ") -> hủy feedback.
    assert_eq!(
        e.peek_post_space_flip(),
        Some(("this ".into(), "thí ".into()))
    );
    assert!(e.apply_post_space_flip());
    e.press('a');
    assert!(!e.export_learning_tsv().unwrap().contains("L1\t"));

    // 3. Lật 1 lần sau Space rồi gõ tiếp 'a' -> học L1("chọn", "this") = +2.
    e.reset();
    assert_eq!(replay(&mut e, "chonj this "), "chọn thí ");
    assert!(e.apply_post_space_flip());
    e.press('a');
    assert!(
        e.export_learning_tsv()
            .unwrap()
            .contains("L1\tchọn\tthis\t2\t1\t0\t2026-12-25")
    );

    // 4. Space thứ hai, Unknown boundary, Backspace, Reset đều hủy quyền Esc sau Space.
    e.reset();
    let _ = replay(&mut e, "this ");
    assert!(e.peek_post_space_flip().is_some());
    e.press(' '); // Space thứ hai
    assert_eq!(e.peek_post_space_flip(), None);

    e.reset();
    for c in "this".chars() {
        e.press(c);
    }
    e.press_with_boundary(' ', BoundaryKind::Unknown);
    assert_eq!(e.peek_post_space_flip(), None);

    e.reset();
    let _ = replay(&mut e, "this ");
    e.backspace();
    assert_eq!(e.peek_post_space_flip(), None);

    e.reset();
    let _ = replay(&mut e, "this ");
    e.reset();
    assert_eq!(e.peek_post_space_flip(), None);
}
