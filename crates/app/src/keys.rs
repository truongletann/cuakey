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

#[cfg_attr(not(windows), allow(dead_code))]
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

/// Phân loại phím và phát hiện tổ hợp `Cmd+Shift` cho macOS — logic thuần, biên dịch trên mọi hệ điều hành.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod mac {
    use super::Kind;
    use cua_core::BoundaryKind;

    /// Mã virtual-key theo Carbon `HIToolbox/Events.h` (`kVK_*`).
    pub mod kvk {
        pub const RETURN: u16 = 0x24;
        pub const TAB: u16 = 0x30;
        pub const SPACE: u16 = 0x31;
        pub const DELETE: u16 = 0x33;
        pub const ESCAPE: u16 = 0x35;
        pub const KEYPAD_ENTER: u16 = 0x4C;
        pub const HOME: u16 = 0x73;
        pub const PAGE_UP: u16 = 0x74;
        pub const FORWARD_DELETE: u16 = 0x75;
        pub const END: u16 = 0x77;
        pub const PAGE_DOWN: u16 = 0x79;
        pub const LEFT: u16 = 0x7B;
        pub const RIGHT: u16 = 0x7C;
        pub const DOWN: u16 = 0x7D;
        pub const UP: u16 = 0x7E;

        pub const F1: u16 = 0x7A;
        pub const F2: u16 = 0x78;
        pub const F3: u16 = 0x63;
        pub const F4: u16 = 0x76;
        pub const F5: u16 = 0x60;
        pub const F6: u16 = 0x61;
        pub const F7: u16 = 0x62;
        pub const F8: u16 = 0x64;
        pub const F9: u16 = 0x65;
        pub const F10: u16 = 0x6D;
        pub const F11: u16 = 0x67;
        pub const F12: u16 = 0x6F;
        pub const F13: u16 = 0x69;
        pub const F14: u16 = 0x6B;
        pub const F15: u16 = 0x71;
        pub const F16: u16 = 0x6A;
        pub const F17: u16 = 0x40;
        pub const F18: u16 = 0x4F;
        pub const F19: u16 = 0x50;
        pub const F20: u16 = 0x5A;

        pub const FUNCTION_KEYS: [u16; 20] = [
            F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19,
            F20,
        ];

        /// Trả về `true` nếu `code` là một phím chức năng `F1..=F20`.
        pub fn is_function_key(code: u16) -> bool {
            FUNCTION_KEYS.contains(&code)
        }
    }

    /// Trạng thái các phím bổ trợ đang giữ trên macOS.
    #[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
    pub struct MacMods {
        pub shift: bool,
        pub caps: bool,
        pub cmd: bool,
        pub ctrl: bool,
        pub option: bool,
    }

    impl MacMods {
        /// `true` nếu một trong các phím tắt hệ thống (`Cmd`, `Ctrl`, `Option`) đang giữ.
        pub fn has_command(self) -> bool {
            self.cmd || self.ctrl || self.option
        }
    }

    /// Bảng chữ cái ANSI US dự phòng khi không đọc được ký tự Unicode từ sự kiện.
    fn ansi_letter(keycode: u16) -> Option<char> {
        Some(match keycode {
            0x00 => 'a',
            0x0B => 'b',
            0x08 => 'c',
            0x02 => 'd',
            0x0E => 'e',
            0x03 => 'f',
            0x05 => 'g',
            0x04 => 'h',
            0x22 => 'i',
            0x26 => 'j',
            0x28 => 'k',
            0x25 => 'l',
            0x2E => 'm',
            0x2D => 'n',
            0x1F => 'o',
            0x23 => 'p',
            0x0C => 'q',
            0x0F => 'r',
            0x01 => 's',
            0x11 => 't',
            0x20 => 'u',
            0x09 => 'v',
            0x0D => 'w',
            0x07 => 'x',
            0x10 => 'y',
            0x06 => 'z',
            _ => return None,
        })
    }

    /// Phân loại sự kiện phím nhấn trên macOS thành [`Kind`].
    pub fn classify(keycode: u16, unicode: Option<char>, mods: MacMods) -> Kind {
        if mods.has_command() {
            return Kind::Reset;
        }
        match keycode {
            kvk::DELETE => return Kind::Backspace,
            kvk::ESCAPE => return Kind::Escape,
            kvk::SPACE | kvk::RETURN | kvk::KEYPAD_ENTER | kvk::TAB => return Kind::Boundary,
            kvk::FORWARD_DELETE
            | kvk::LEFT
            | kvk::RIGHT
            | kvk::DOWN
            | kvk::UP
            | kvk::HOME
            | kvk::END
            | kvk::PAGE_UP
            | kvk::PAGE_DOWN => return Kind::Reset,
            c if kvk::is_function_key(c) => return Kind::Reset,
            _ => {}
        }
        match unicode {
            Some(ch) if ch.is_ascii_alphabetic() => Kind::Letter(ch),
            Some(ch) if !ch.is_control() => Kind::Boundary,
            Some(_) => Kind::Ignore,
            None => match ansi_letter(keycode) {
                Some(c) => Kind::Letter(if mods.shift != mods.caps {
                    c.to_ascii_uppercase()
                } else {
                    c
                }),
                None => Kind::Ignore,
            },
        }
    }

    /// Xác định ký tự và loại ranh giới cho phím kết thúc từ trên macOS.
    /// Không bao giờ giả `BoundaryKind::PhysicalSpace` khi không đọc được ký tự hoặc không phải phím Space vật lý.
    pub fn boundary_char_and_kind(keycode: u16, unicode: Option<char>) -> (char, BoundaryKind) {
        match keycode {
            kvk::SPACE => return (' ', BoundaryKind::PhysicalSpace),
            kvk::RETURN | kvk::KEYPAD_ENTER => return ('\n', BoundaryKind::OtherWhitespace),
            kvk::TAB => return ('\t', BoundaryKind::OtherWhitespace),
            _ => {}
        }
        if let Some(c) =
            unicode.filter(|c| !c.is_ascii_alphabetic() && (!c.is_control() || c.is_whitespace()))
        {
            let kind = if c.is_whitespace() {
                BoundaryKind::OtherWhitespace
            } else {
                BoundaryKind::Punctuation
            };
            (c, kind)
        } else {
            (' ', BoundaryKind::Unknown)
        }
    }

    /// Phát hiện bấm-rồi-nhả `Cmd+Shift` trên macOS mà không xen phím thường, chuột hoặc modifier thứ ba.
    #[derive(Default, Debug)]
    pub struct ToggleDetector {
        cmd: bool,
        shift: bool,
        armed: bool,
        disarmed_until_release: bool,
    }

    impl ToggleDetector {
        /// Cập nhật trạng thái modifier từ `kCGEventFlagsChanged`.
        /// Trả về `true` đúng một lần khi nhả `Cmd` hoặc `Shift` của một tổ hợp `Cmd+Shift` sạch.
        pub fn on_flags(&mut self, cmd: bool, shift: bool, other_mod: bool) -> bool {
            self.cmd = cmd;
            self.shift = shift;

            if other_mod {
                self.armed = false;
                self.disarmed_until_release = cmd && shift;
                return false;
            }

            if cmd && shift {
                if !self.disarmed_until_release {
                    self.armed = true;
                }
                return false;
            }

            self.disarmed_until_release = false;
            std::mem::take(&mut self.armed)
        }

        /// Hủy tổ hợp đang chờ khi có phím thường nhấn xuống (vd. `Cmd+Shift+P`).
        pub fn on_key_down(&mut self) {
            self.cancel();
        }

        /// Hủy tổ hợp đang chờ (vd. `Cmd+Shift+Click` chuột).
        pub fn cancel(&mut self) {
            self.armed = false;
            if self.cmd && self.shift {
                self.disarmed_until_release = true;
            }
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

#[cfg(test)]
mod mac_tests {
    use super::Kind;
    use super::mac::{self, MacMods, ToggleDetector, kvk};
    use cua_core::BoundaryKind;

    const NONE: MacMods = MacMods {
        shift: false,
        caps: false,
        cmd: false,
        ctrl: false,
        option: false,
    };

    #[test]
    fn mac_classify_chu_hoa_thuong() {
        assert_eq!(mac::classify(0x00, Some('a'), NONE), Kind::Letter('a'));
        assert_eq!(
            mac::classify(
                0x06,
                Some('Z'),
                MacMods {
                    shift: true,
                    ..NONE
                }
            ),
            Kind::Letter('Z')
        );
        // Dự phòng bảng phím ANSI khi unicode là None: Shift XOR CapsLock
        assert_eq!(mac::classify(0x00, None, NONE), Kind::Letter('a'));
        assert_eq!(
            mac::classify(
                0x00,
                None,
                MacMods {
                    shift: true,
                    ..NONE
                }
            ),
            Kind::Letter('A')
        );
        assert_eq!(
            mac::classify(0x00, None, MacMods { caps: true, ..NONE }),
            Kind::Letter('A')
        );
        assert_eq!(
            mac::classify(
                0x00,
                None,
                MacMods {
                    shift: true,
                    caps: true,
                    ..NONE
                }
            ),
            Kind::Letter('a')
        );
        // Kiểm tra thêm một số mã ANSI khác (Z = 0x06, M = 0x2E)
        assert_eq!(mac::classify(0x06, None, NONE), Kind::Letter('z'));
        assert_eq!(
            mac::classify(
                0x2E,
                None,
                MacMods {
                    shift: true,
                    ..NONE
                }
            ),
            Kind::Letter('M')
        );
    }

    #[test]
    fn mac_classify_dac_biet_va_reset() {
        assert_eq!(mac::classify(kvk::DELETE, None, NONE), Kind::Backspace);
        assert_eq!(mac::classify(kvk::ESCAPE, None, NONE), Kind::Escape);

        // Ranh giới từ
        assert_eq!(mac::classify(kvk::SPACE, Some(' '), NONE), Kind::Boundary);
        assert_eq!(mac::classify(kvk::RETURN, Some('\r'), NONE), Kind::Boundary);
        assert_eq!(
            mac::classify(kvk::KEYPAD_ENTER, Some('\r'), NONE),
            Kind::Boundary
        );
        assert_eq!(mac::classify(kvk::TAB, Some('\t'), NONE), Kind::Boundary);
        assert_eq!(mac::classify(0x12, Some('1'), NONE), Kind::Boundary);
        assert_eq!(mac::classify(0x2B, Some(','), NONE), Kind::Boundary);

        // Phím điều hướng & xóa tiến → Reset
        for code in [
            kvk::LEFT,
            kvk::RIGHT,
            kvk::DOWN,
            kvk::UP,
            kvk::FORWARD_DELETE,
            kvk::HOME,
            kvk::END,
            kvk::PAGE_UP,
            kvk::PAGE_DOWN,
        ] {
            assert_eq!(
                mac::classify(code, None, NONE),
                Kind::Reset,
                "nav key 0x{code:x}"
            );
        }

        // F1..F20 → Reset
        let f_keys: [u16; 20] = [
            0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B,
            0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A,
        ];
        for code in f_keys {
            assert!(kvk::is_function_key(code), "F-key 0x{code:x}");
            assert_eq!(
                mac::classify(code, None, NONE),
                Kind::Reset,
                "F-key 0x{code:x}"
            );
        }
        assert!(!kvk::is_function_key(0x00));

        // Bất kỳ phím nào kèm Cmd, Ctrl, hoặc Option → Reset
        for mods in [
            MacMods { cmd: true, ..NONE },
            MacMods { ctrl: true, ..NONE },
            MacMods {
                option: true,
                ..NONE
            },
        ] {
            assert!(mods.has_command());
            assert_eq!(mac::classify(0x00, Some('a'), mods), Kind::Reset);
            assert_eq!(mac::classify(kvk::SPACE, Some(' '), mods), Kind::Reset);
            assert_eq!(mac::classify(kvk::DELETE, None, mods), Kind::Reset);
        }
        assert!(!NONE.has_command());

        // Ký tự điều khiển hoặc mã không phải chữ không có unicode → Ignore
        assert_eq!(mac::classify(0x72, Some('\x00'), NONE), Kind::Ignore);
        assert_eq!(mac::classify(0x72, None, NONE), Kind::Ignore);
    }

    #[test]
    fn mac_boundary_char_and_kind_khong_gia_space() {
        assert_eq!(
            mac::boundary_char_and_kind(kvk::SPACE, Some(' ')),
            (' ', BoundaryKind::PhysicalSpace)
        );
        assert_eq!(
            mac::boundary_char_and_kind(kvk::SPACE, None),
            (' ', BoundaryKind::PhysicalSpace)
        );
        assert_eq!(
            mac::boundary_char_and_kind(kvk::RETURN, Some('\r')),
            ('\n', BoundaryKind::OtherWhitespace)
        );
        assert_eq!(
            mac::boundary_char_and_kind(kvk::KEYPAD_ENTER, Some('\r')),
            ('\n', BoundaryKind::OtherWhitespace)
        );
        assert_eq!(
            mac::boundary_char_and_kind(kvk::TAB, Some('\t')),
            ('\t', BoundaryKind::OtherWhitespace)
        );
        assert_eq!(
            mac::boundary_char_and_kind(0x13, Some('@')),
            ('@', BoundaryKind::Punctuation)
        );
        assert_eq!(
            mac::boundary_char_and_kind(0x13, Some('\u{00A0}')),
            ('\u{00A0}', BoundaryKind::OtherWhitespace)
        );
        // Không phải phím Space vật lý + không đọc được unicode → Unknown, không giả Space
        assert_eq!(
            mac::boundary_char_and_kind(0x2B, None),
            (' ', BoundaryKind::Unknown)
        );
        // Không phải phím Space vật lý nhưng tạo ra ' ' → OtherWhitespace, không giả PhysicalSpace
        assert_eq!(
            mac::boundary_char_and_kind(0x2B, Some(' ')),
            (' ', BoundaryKind::OtherWhitespace)
        );
    }

    #[test]
    fn mac_toggle_cmd_shift_nha_phim_nao_truoc_cung_doi_mot_lan() {
        // Nhấn Cmd → Cmd+Shift → nhả Shift (true) → nhả Cmd (false)
        let mut t = ToggleDetector::default();
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(true, true, false));
        assert!(t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));

        // Nhấn Shift → Cmd+Shift → nhả Cmd (true) → nhả Shift (false)
        assert!(!t.on_flags(false, true, false));
        assert!(!t.on_flags(true, true, false));
        assert!(t.on_flags(false, true, false));
        assert!(!t.on_flags(false, false, false));
    }

    #[test]
    fn mac_toggle_huy_khi_xen_phim_chuot_hoac_modifier_thu_ba() {
        // Cmd+Shift+P (on_key_down) → nhả Shift không đổi
        let mut t = ToggleDetector::default();
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(true, true, false));
        t.on_key_down();
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));

        // Cmd+Shift + click chuột (cancel) → nhả Shift không đổi
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(true, true, false));
        t.cancel();
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));

        // Cmd+Shift → thêm Option (other_mod=true) → nhả Option (phải vẫn hủy!) → nhả Shift không đổi
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(true, true, false));
        assert!(!t.on_flags(true, true, true));
        assert!(!t.on_flags(true, true, false));
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));

        // Sau khi nhả hẳn, một tổ hợp Cmd+Shift mới phải hoạt động bình thường trở lại
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(true, true, false));
        assert!(t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));

        // Chỉ bấm Cmd đơn lẻ hoặc chỉ bấm Shift đơn lẻ → không đổi
        assert!(!t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));
        assert!(!t.on_flags(false, true, false));
        assert!(!t.on_flags(false, false, false));

        // Gõ phím thường trước đó không làm hỏng tổ hợp Cmd+Shift đồng thời sau đó
        t.on_key_down();
        assert!(!t.on_flags(true, true, false));
        assert!(t.on_flags(true, false, false));
        assert!(!t.on_flags(false, false, false));
    }
}
