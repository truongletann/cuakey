//! Test hành vi gõ Telex: chuỗi phím → chữ hiện trên màn hình.
//! Ký hiệu đặc biệt trong chuỗi phím: `<` = Backspace, `~` = Esc.

use cua_core::{Action, Engine};

/// Mô phỏng màn hình: áp từng Action của engine lên một buffer ký tự.
fn typed(keys: &str) -> String {
    let mut e = Engine::new();
    let mut screen: Vec<char> = Vec::new();
    for k in keys.chars() {
        let (a, key_char) = match k {
            '<' => (e.backspace(), None),
            '~' => (e.escape(), None),
            c => (e.press(c), Some(c)),
        };
        apply(&mut screen, &a);
        if a.pass {
            match (k, key_char) {
                ('<', _) => {
                    screen.pop();
                }
                (_, Some(c)) => screen.push(c),
                _ => {}
            }
        }
    }
    screen.into_iter().collect()
}

fn apply(screen: &mut Vec<char>, a: &Action) {
    for _ in 0..a.delete {
        screen.pop();
    }
    screen.extend(a.insert.chars());
}

#[track_caller]
fn check(cases: &[(&str, &str)]) {
    for (keys, want) in cases {
        assert_eq!(typed(keys), *want, "phím: {keys:?}");
    }
}

#[test]
fn dau_mu_mong() {
    check(&[
        ("aa", "â"),
        ("aw", "ă"),
        ("ee", "ê"),
        ("oo", "ô"),
        ("ow", "ơ"),
        ("uw", "ư"),
        ("dd", "đ"),
        ("w", "w"),
        ("tw", "tw"),
        ("tuw", "tư"),
    ]);
}

#[test]
fn dau_thanh() {
    check(&[
        ("as", "á"),
        ("af", "à"),
        ("ar", "ả"),
        ("ax", "ã"),
        ("aj", "ạ"),
        ("asz", "a"),
        ("asf", "à"),
        ("aas", "ấ"),
    ]);
}

#[test]
fn tu_thong_dung() {
    check(&[
        ("vieetj", "việt"),
        ("tieengs", "tiếng"),
        ("tieesng", "tiếng"),
        ("luwu", "lưu"),
        ("huowu", "hươu"),
        ("nguowif", "người"),
        ("nguwowif", "người"),
        ("muwa", "mưa"),
        ("hoawcj", "hoặc"),
        ("toans", "toán"),
        ("gias", "giá"),
        ("gif", "gì"),
        ("quoocs", "quốc"),
        ("cuar", "của"),
        ("ddoongf", "đồng"),
        ("chuyeenj", "chuyện"),
        ("ruowuj", "rượu"),
        ("khuyeens", "khuyến"),
        ("nhuwngx", "những"),
    ]);
}

#[test]
fn kieu_dau_cu() {
    check(&[
        ("hoaf", "hòa"),
        ("thuyr", "thủy"),
        ("khoer", "khỏe"),
        ("hoans", "hoán"),
        ("thuys", "thúy"),
        ("quaf", "quà"),
    ]);
}

#[test]
fn go_dup_huy_dau() {
    check(&[
        ("ass", "as"),
        ("aaa", "aa"),
        ("ddd", "dd"),
        ("uww", "uw"),
        ("aww", "aw"),
        ("oww", "ow"),
        ("uoww", "uow"),
        ("thiss", "this"),
    ]);
}

#[test]
fn chu_hoa() {
    check(&[
        ("Vieejt", "Việt"),
        ("VIEEJT", "VIỆT"),
        ("DDi", "Đi"),
        ("Ddi", "Đi"),
        ("NGUOWIF", "NGƯỜI"),
    ]);
}

#[test]
fn ranh_gioi_tu() {
    check(&[
        ("as1", "á1"),
        ("vieetj nam", "việt nam"),
        ("as,bs", "á,bs"),
        ("add", "add"),
    ]);
}

#[test]
fn khoi_phuc_tieng_anh() {
    check(&[
        ("text ", "text "),
        ("keep ", "keep "),
        ("class ", "class "),
        ("for ", "for "),
        ("return ", "return "),
        ("world ", "world "),
        ("hello ", "hello "),
        ("wow ", "wow "),
    ]);
}

#[test]
fn tu_tieng_anh_ngan() {
    // Từ tiếng Anh thông dụng mà Telex biến thành chữ Việt hiếm gặp → khôi phục khi hết từ.
    check(&[
        ("is ", "is "),
        ("if ", "if "),
        ("of ", "of "),
        ("or ", "or "),
        ("us,", "us,"),
    ]);
    // Viết hoa vẫn khôi phục.
    check(&[("If ", "If ")]);
    // P3: "is" có PreferRaw nên giữ "is" ngay trước Space (không nháy "í").
    check(&[("is", "is")]);
}

#[test]
fn gioi_han_da_biet() {
    // Trùng chữ Việt thật (Mĩ, thí sinh, á) nên không khôi phục.
    check(&[("mix ", "mĩ "), ("this ", "thí "), ("as ", "á ")]);
}

#[test]
fn keo_dai_chu() {
    check(&[("trowifiii", "trờiiii"), ("ddaayyy", "đâyyy")]);
}

#[test]
fn smart_bypass_camel_case() {
    check(&[
        ("myVar", "myVar"),
        ("userId", "userId"),
        ("getString", "getString"),
    ]);
}

#[test]
fn esc_tra_ve_phim_goc() {
    check(&[("vieetj~", "vieetj"), ("vieetj~s", "vieetjs")]);
}

#[test]
fn backspace() {
    check(&[
        ("tieengs<g", "tiếng"),
        ("vieetj<<", "vi"),
        ("as<", ""),
        ("vieet<s", "viế"),
    ]);
}

#[test]
fn action_toi_thieu() {
    let mut e = Engine::new();
    // Chữ thường: cho phím đi thẳng, không xóa gì.
    let a = e.press('v');
    assert!(a.pass && a.delete == 0 && a.insert.is_empty());
    for c in "iee".chars() {
        e.press(c);
    }
    e.press('t');
    // "viêt" + j -> "việt": giữ "vi", xóa 2 ký tự, gõ "ệt".
    let a = e.press('j');
    assert_eq!((a.delete, a.insert.as_str(), a.pass), (2, "ệt", false));
}

#[test]
fn reset_xoa_bo_dem() {
    let mut e = Engine::new();
    e.press('a');
    e.reset();
    // Sau reset, 's' không còn áp dấu cho 'a' trước đó.
    let a = e.press('s');
    assert!(a.pass && a.delete == 0);
}

#[test]
fn ca_bien_them() {
    check(&[
        ("giaf", "già"),
        ("gioongs", "giống"),
        ("ngoaif", "ngoài"),
        ("thuowr", "thuở"),
        ("huow", "huơ"),
        ("thuowngf", "thường"),
        ("dduwowngf", "đường"),
        ("tuwj", "tự"),
        ("yeeu", "yêu"),
        ("khuyar", "khuỷa"),
        ("Tieengs Vieejt", "Tiếng Việt"),
        ("xoong", "xông"),
        ("quyeets", "quyết"),
        ("chaof", "chào"),
        ("bawngf", "bằng"),
        ("ddaau", "đâu"),
        ("hieeur", "hiểu"),
    ]);
}

#[test]
fn action_ghi_ro_chu_bi_xoa() {
    let mut e = Engine::new();
    for c in "viee".chars() {
        e.press(c);
    }
    e.press('t');
    let a = e.press('j');
    assert_eq!((a.removed.as_str(), a.insert.as_str()), ("êt", "ệt"));
    assert_eq!(a.delete, a.removed.chars().count());
    // Khôi phục cấu trúc khi gõ Space (ví dụ "keep" -> "kêp" không hợp lệ, trả về "keep").
    // ("is" ở P3 đã giữ "is" ngay trong từ nên không còn xóa "í" ở Space.)
    let mut e = Engine::new();
    for c in "keep".chars() {
        e.press(c);
    }
    let a = e.press(' ');
    assert_eq!(
        (a.removed.as_str(), a.insert.as_str(), a.pass),
        ("êp", "eep", true)
    );
}

#[test]
fn viet_tat_bat_dau_bang_d() {
    // Chữ viết tắt toàn phụ âm bắt đầu bằng đ: giữ đ, không trả về phím gốc.
    check(&[
        ("ddc", "đc"),
        ("ddc ", "đc "),
        ("ddt ", "đt "),
        ("ddk,", "đk,"),
        ("DDC ", "ĐC "),
        ("Ddc ", "Đc "),
    ]);
    // Không ảnh hưởng chỗ khác.
    check(&[("add ", "add "), ("ddca ", "ddca "), ("dc ", "dc ")]);
}

#[test]
fn a_mu_a_trang_dung_rieng() {
    // Tên chữ cái â, ă đứng một mình (không phụ âm, không dấu thanh) được giữ.
    check(&[("aa ", "â "), ("aw ", "ă "), ("AA ", "Â "), ("Aw,", "Ă,")]);
    // Có dấu thanh hoặc có phụ âm mà sai luật thì vẫn trả về phím gốc.
    check(&[
        ("aas ", "aas "),
        ("aws ", "aws "),
        ("taa ", "taa "),
        ("aan ", "ân "),
    ]);
}

#[test]
fn khong_dung_mu_va_w_muon() {
    // Dấu mũ và w chỉ áp dụng khi gõ liền ngay sau nguyên âm.
    check(&[
        ("data ", "data "),
        ("here ", "here "),
        ("there ", "there "),
        ("code ", "code "),
        ("khongo ", "khongo "),
        ("vietej ", "vietej "),
        ("vietje ", "vietje "),
        ("toio ", "toio "),
        ("luuw ", "luuw "),
        ("huouw ", "huouw "),
        ("nguoiwf ", "nguoiwf "),
        ("quow ", "quơ "),
    ]);
}

#[test]
fn keo_dai_sau_phim_dau() {
    // Lặp nguyên âm ngay sau phím dấu: từ 2 chữ thừa trở lên là kéo dài chữ.
    check(&[("trowifii ", "trờiii "), ("trowifiii ", "trờiiii ")]);
}
