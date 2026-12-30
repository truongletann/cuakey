//! Phân loại phím và phát hiện Ctrl+Shift — logic thuần, không gọi API hệ điều hành.

/// Mã virtual-key (giá trị theo Win32, khai báo lại để module này độc lập hệ điều hành).
#[cfg_attr(not(windows), allow(dead_code))]
pub mod vk {
    pub const BACK: u32 = 0x08;
    pub const TAB: u32 = 0x09;
    pub const RETURN: u32 = 0x0D;
    pub const SHIFT: u32 = 0x10;
    pub const CONTROL: u32 = 0x11;
    pub const MENU: u32 = 0x12;
    pub const CAPITAL: u32 = 0x14;
    pub const ESCAPE: u32 = 0x1B;
    pub const SPACE: u32 = 0x20;
    pub const PRIOR: u32 = 0x21;
    pub const DOWN: u32 = 0x28;
    pub const INSERT: u32 = 0x2D;
    pub const DELETE: u32 = 0x2E;
    pub const KEY_0: u32 = 0x30;
    pub const KEY_9: u32 = 0x39;
    pub const KEY_A: u32 = 0x41;
    pub const KEY_Z: u32 = 0x5A;
    pub const LWIN: u32 = 0x5B;
    pub const RWIN: u32 = 0x5C;
    pub const NUMPAD0: u32 = 0x60;
    pub const DIVIDE: u32 = 0x6F;
    pub const F1: u32 = 0x70;
    pub const F24: u32 = 0x87;
    pub const LSHIFT: u32 = 0xA0;
    pub const RSHIFT: u32 = 0xA1;
    pub const LCONTROL: u32 = 0xA2;
    pub const RCONTROL: u32 = 0xA3;
    pub const RMENU: u32 = 0xA5;
    pub const OEM_1: u32 = 0xBA;
    pub const OEM_3: u32 = 0xC0;
    pub const OEM_4: u32 = 0xDB;
    pub const OEM_8: u32 = 0xDF;
    pub const OEM_102: u32 = 0xE2;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Chữ cái a–z / A–Z, đưa vào engine.
    Letter(char),
    Backspace,
    Escape,
    /// Kết thúc từ: Space, Enter, Tab, số, dấu câu.
    Boundary,
    /// Mất ngữ cảnh con trỏ: phím điều hướng, Delete, phím tắt Ctrl/Alt/Win + phím.
    Reset,
    /// Phím bổ trợ đứng riêng hoặc phím không tạo ký tự: bỏ qua.
    Ignore,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Mods {
    pub shift: bool,
    pub caps: bool,
    /// Ctrl, Alt hoặc Win đang giữ.
    pub command: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_modifier(v: u32) -> bool {
    matches!(
        v,
        vk::SHIFT | vk::CONTROL | vk::MENU | vk::CAPITAL | vk::LWIN | vk::RWIN | vk::LSHIFT
            ..=vk::RMENU
    )
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn classify(v: u32, m: Mods) -> Kind {
    if is_modifier(v) {
        return Kind::Ignore;
    }
    if m.command {
        return Kind::Reset;
    }
    match v {
        vk::KEY_A..=vk::KEY_Z => {
            let c = char::from(b'a' + (v - vk::KEY_A) as u8);
            Kind::Letter(if m.shift != m.caps {
                c.to_ascii_uppercase()
            } else {
                c
            })
        }
        vk::BACK => Kind::Backspace,
        vk::ESCAPE => Kind::Escape,
        vk::SPACE | vk::RETURN | vk::TAB => Kind::Boundary,
        vk::KEY_0..=vk::KEY_9 | vk::NUMPAD0..=vk::DIVIDE => Kind::Boundary,
        vk::OEM_1..=vk::OEM_3 | vk::OEM_4..=vk::OEM_8 | vk::OEM_102 => Kind::Boundary,
        // F2 (sửa ô/đổi tên), F3 (tìm), F6 (thanh địa chỉ)… chuyển focus: bỏ từ đang gõ.
        vk::PRIOR..=vk::DOWN | vk::INSERT | vk::DELETE | vk::F1..=vk::F24 => Kind::Reset,
        _ => Kind::Ignore,
    }
}

/// Phát hiện bấm-rồi-nhả Ctrl+Shift mà không xen phím nào khác.
/// Nhờ vậy không đụng các phím tắt Ctrl+Shift+P/F/K… của IDE.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Default, Debug)]
pub struct ToggleDetector {
    ctrl: bool,
    shift: bool,
    armed: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl ToggleDetector {
    /// Hủy tổ hợp đang chờ (vd. Ctrl+Shift+Click trên trình duyệt/IDE không phải chuyển chế độ).
    pub fn cancel(&mut self) {
        self.armed = false;
    }

    /// Gọi cho mọi sự kiện phím. Trả về true khi cần chuyển Anh/Việt.
    pub fn event(&mut self, v: u32, down: bool) -> bool {
        let is_ctrl = matches!(v, vk::CONTROL | vk::LCONTROL | vk::RCONTROL);
        let is_shift = matches!(v, vk::SHIFT | vk::LSHIFT | vk::RSHIFT);
        if is_ctrl {
            self.ctrl = down;
        } else if is_shift {
            self.shift = down;
        } else if down {
            self.armed = false;
            return false;
        } else {
            return false;
        }
        if down {
            if self.ctrl && self.shift {
                self.armed = true;
            }
            false
        } else {
            std::mem::take(&mut self.armed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods {
        shift: false,
        caps: false,
        command: false,
    };

    #[test]
    fn chu_cai_hoa_thuong() {
        assert_eq!(classify(vk::KEY_A, NONE), Kind::Letter('a'));
        assert_eq!(
            classify(
                vk::KEY_Z,
                Mods {
                    shift: true,
                    ..NONE
                }
            ),
            Kind::Letter('Z')
        );
        assert_eq!(
            classify(vk::KEY_A + 3, Mods { caps: true, ..NONE }),
            Kind::Letter('D')
        );
        assert_eq!(
            classify(
                vk::KEY_A + 3,
                Mods {
                    caps: true,
                    shift: true,
                    ..NONE
                }
            ),
            Kind::Letter('d')
        );
    }

    #[test]
    fn phim_chuc_nang_reset() {
        for v in [0x70, 0x71, 0x72, 0x75, 0x87] {
            assert_eq!(classify(v, NONE), Kind::Reset, "F-key 0x{v:x}");
        }
    }

    #[test]
    fn phim_tat_va_dieu_huong_reset() {
        assert_eq!(
            classify(
                vk::KEY_A,
                Mods {
                    command: true,
                    ..NONE
                }
            ),
            Kind::Reset
        );
        assert_eq!(classify(0x25, NONE), Kind::Reset); // Left
        assert_eq!(classify(vk::DELETE, NONE), Kind::Reset);
    }

    #[test]
    fn ranh_gioi_va_bo_qua() {
        assert_eq!(classify(vk::SPACE, NONE), Kind::Boundary);
        assert_eq!(classify(vk::RETURN, NONE), Kind::Boundary);
        assert_eq!(classify(0x31, NONE), Kind::Boundary); // '1'
        assert_eq!(classify(0xBC, NONE), Kind::Boundary); // ','
        assert_eq!(classify(vk::LSHIFT, NONE), Kind::Ignore);
        assert_eq!(classify(0x14, NONE), Kind::Ignore); // CapsLock
    }

    #[test]
    fn ctrl_shift_bam_nha() {
        let mut t = ToggleDetector::default();
        assert!(!t.event(vk::LCONTROL, true));
        assert!(!t.event(vk::LSHIFT, true));
        assert!(t.event(vk::LSHIFT, false));
    }

    #[test]
    fn ctrl_shift_p_khong_chuyen() {
        let mut t = ToggleDetector::default();
        t.event(vk::LCONTROL, true);
        t.event(vk::LSHIFT, true);
        t.event(0x50, true); // P
        t.event(0x50, false);
        assert!(!t.event(vk::LSHIFT, false));
        assert!(!t.event(vk::LCONTROL, false));
    }

    #[test]
    fn ctrl_shift_click_khong_chuyen() {
        let mut t = ToggleDetector::default();
        t.event(vk::LCONTROL, true);
        t.event(vk::LSHIFT, true);
        t.cancel(); // click chuột giữa chừng
        assert!(!t.event(vk::LSHIFT, false));
        assert!(!t.event(vk::LCONTROL, false));
    }

    #[test]
    fn chi_ctrl_khong_chuyen() {
        let mut t = ToggleDetector::default();
        t.event(vk::LCONTROL, true);
        assert!(!t.event(vk::LCONTROL, false));
    }
}
