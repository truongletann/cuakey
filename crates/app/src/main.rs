//! `cua` — bộ gõ Telex cho lập trình viên.

// Không mở cửa sổ console khi chạy nền; lệnh CLI tự gắn vào console của terminal cha.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]

mod apps;
mod common;
mod install;
mod keys;
#[cfg(target_os = "macos")]
mod macos;
mod update;
#[cfg(windows)]
mod win;

use std::process::ExitCode;

#[cfg(not(target_os = "macos"))]
const HELP: &str = "\
CuaKey (`cua`) — bộ gõ Telex song ngữ Việt–Anh cho lập trình viên

Cách dùng:
  cua                    chạy bộ gõ (icon V/E ở khay hệ thống)
  cua --debug            chạy và in phím bắt được, bộ đệm, số Backspace gửi đi
  cua learn              xem hồ sơ học cá nhân (%APPDATA%\\cua\\learn.tsv)
  cua learn --clear      xóa sạch hồ sơ học cá nhân
  cua install            đăng ký chạy cùng Windows (hỏi quyền Admin 1 lần)
  cua uninstall          gỡ khởi động cùng Windows, dừng cua
  cua uninstall --all    như trên + xóa cấu hình và chính file cua.exe
  cua update             tải bản mới từ GitHub, kiểm chữ ký rồi cài
  cua update --check     chỉ kiểm tra có bản mới không
  cua --version

Cấu hình (tùy chọn): %APPDATA%\\cua\\config.toml
";

#[cfg(target_os = "macos")]
const HELP: &str = "\
CuaKey (`cua`) — bộ gõ Telex song ngữ Việt–Anh cho lập trình viên (macOS)

Cách dùng:
  cua                    chạy bộ gõ (icon V/E trên Menu Bar, Cmd+Shift chuyển Anh/Việt)
  cua --debug            chạy và in phím bắt được, bộ đệm, số Backspace gửi đi
  cua learn              xem hồ sơ học cá nhân (~/Library/Application Support/cua/learn.tsv)
  cua learn --clear      xóa sạch hồ sơ học cá nhân
  cua install            cài ~/Applications/CuaKey.app và chạy cùng macOS (LaunchAgent)
  cua uninstall          gỡ khởi động cùng macOS, dừng cua
  cua uninstall --all    như trên + xóa cấu hình, symlink và CuaKey.app
  cua update             tải bản mới từ GitHub, kiểm chữ ký rồi cài
  cua update --check     chỉ kiểm tra có bản mới không
  cua --version

Cấu hình (tùy chọn): ~/Library/Application Support/cua/config.toml
";

/// Cờ ẩn cho install/uninstall (dùng khi cua tự gọi lại chính nó).
#[derive(Clone, Default)]
struct Setup {
    /// Hiện hộp thoại báo kết quả (chạy bằng nhấp đúp / từ menu khay).
    notify: bool,
    /// PID tiến trình cha đang chờ bản chạy quyền Admin.
    parent: Vec<u32>,
}

enum Cmd {
    /// `plain`: chạy không kèm tham số nào (nhấp đúp file exe).
    Run {
        debug: bool,
        plain: bool,
    },
    Install(Setup),
    Uninstall {
        all: bool,
        setup: Setup,
    },
    Update {
        check: bool,
        notify: bool,
    },
    Learn {
        clear: bool,
    },
    Help,
    Version,
}

fn parse() -> Result<Cmd, lexopt::Error> {
    use lexopt::prelude::*;
    let mut p = lexopt::Parser::from_env();
    let (mut sub, mut debug, mut all, mut any) = (None, false, false, false);
    let (mut check, mut clear) = (false, false);
    let (mut help, mut version) = (false, false);
    let mut setup = Setup::default();
    while let Some(arg) = p.next()? {
        any = true;
        match arg {
            Long("debug") => debug = true,
            Long("all") => all = true,
            Long("notify") => setup.notify = true,
            Long("parent") => setup.parent.push(p.value()?.parse()?),
            Long("check") => check = true,
            Long("list") => {}
            Long("clear") => clear = true,
            Long("help") | Short('h') => help = true,
            Long("version") | Short('V') => version = true,
            Value(v) if sub.is_none() => {
                sub = Some(match v.to_str() {
                    Some("install") => "install",
                    Some("uninstall") => "uninstall",
                    Some("update") => "update",
                    Some("learn") => "learn",
                    _ => return Err(Value(v).unexpected()),
                })
            }
            arg => return Err(arg.unexpected()),
        }
    }
    Ok(match (help, version, sub) {
        (true, _, _) => Cmd::Help,
        (_, true, _) => Cmd::Version,
        (_, _, Some("install")) => Cmd::Install(setup),
        (_, _, Some("uninstall")) => Cmd::Uninstall { all, setup },
        (_, _, Some("learn")) => Cmd::Learn { clear },
        (_, _, Some(_)) => Cmd::Update {
            check,
            notify: setup.notify,
        },
        (_, _, None) => Cmd::Run { debug, plain: !any },
    })
}

#[cfg(windows)]
const ASK_INSTALL: &str = "Cài cua vào máy?\n\n\
• Có: cài để cua tự chạy mỗi lần mở máy và gõ được trong ứng dụng chạy quyền Admin \
(Windows sẽ hỏi quyền Admin một lần).\n\
• Không: chỉ chạy thử lần này.";

fn main() -> ExitCode {
    #[cfg(windows)]
    let has_console = win::attach_console();
    #[cfg(target_os = "macos")]
    let has_console = macos::is_tty();
    #[cfg(not(any(windows, target_os = "macos")))]
    let has_console = true;

    let cmd = match parse() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("lỗi: {e}\n\n{HELP}");
            return ExitCode::FAILURE;
        }
    };
    let result = match cmd {
        Cmd::Help => {
            print!("{HELP}");
            Ok(())
        }
        Cmd::Version => {
            println!("cua {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        // Nhấp đúp bản chưa cài (không có terminal): hỏi cài hay chỉ chạy thử.
        Cmd::Run {
            debug: false,
            plain: true,
        } if !has_console && offer_install() => install(Setup {
            notify: true,
            parent: Vec::new(),
        }),
        Cmd::Run { debug, .. } => run(debug),
        Cmd::Install(setup) => install(setup),
        Cmd::Uninstall { all, setup } => uninstall(all, setup),
        Cmd::Update { check, notify } => update(check, notify),
        Cmd::Learn { clear } => learn(clear),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lỗi: {e}");
            if !has_console {
                show_error(&e);
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn load_config() -> Result<cua_core::Config, String> {
    common::load_config(&win::setup::config_dir()?)
}

/// Lựa chọn Anh/Việt theo app đã lưu từ lần chạy trước. File hỏng thì bỏ qua (tự ghi lại sau).
#[cfg(windows)]
fn load_saved_apps() -> std::collections::HashMap<String, bool> {
    win::setup::config_dir()
        .map(|d| common::load_saved_apps(&d))
        .unwrap_or_default()
}

#[cfg(windows)]
fn run(debug: bool) -> Result<(), String> {
    win::run(debug, load_config()?, load_saved_apps())
}

#[cfg(windows)]
fn offer_install() -> bool {
    !win::setup::is_installed_copy() && win::setup::ask(ASK_INSTALL)
}

#[cfg(windows)]
fn show_error(e: &str) {
    win::setup::message(&format!("Lỗi: {e}"), true);
}

#[cfg(windows)]
fn install(s: Setup) -> Result<(), String> {
    win::setup::install(win::setup::Opts {
        notify: s.notify,
        parent: s.parent,
    })
}

#[cfg(windows)]
fn uninstall(all: bool, s: Setup) -> Result<(), String> {
    win::setup::uninstall(
        all,
        win::setup::Opts {
            notify: s.notify,
            parent: s.parent,
        },
    )
}

#[cfg(windows)]
fn update(check: bool, notify: bool) -> Result<(), String> {
    win::setup::update(check, notify)
}

#[cfg(windows)]
fn learn(clear: bool) -> Result<(), String> {
    common::learn_cmd(&win::learn_file()?, clear)
}

#[cfg(target_os = "macos")]
fn load_config() -> Result<cua_core::Config, String> {
    common::load_config(&macos::setup::config_dir()?)
}

/// Lựa chọn Anh/Việt theo app đã lưu từ lần chạy trước. File hỏng thì bỏ qua (tự ghi lại sau).
#[cfg(target_os = "macos")]
fn load_saved_apps() -> std::collections::HashMap<String, bool> {
    macos::setup::config_dir()
        .map(|d| common::load_saved_apps(&d))
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn run(debug: bool) -> Result<(), String> {
    macos::run(debug, load_config()?, load_saved_apps())
}

#[cfg(target_os = "macos")]
fn offer_install() -> bool {
    false
}

#[cfg(target_os = "macos")]
fn show_error(e: &str) {
    macos::setup::message(&format!("Lỗi: {e}"), true);
}

#[cfg(target_os = "macos")]
fn install(s: Setup) -> Result<(), String> {
    macos::setup::install(macos::setup::Opts {
        notify: s.notify,
        parent: s.parent,
    })
}

#[cfg(target_os = "macos")]
fn uninstall(all: bool, s: Setup) -> Result<(), String> {
    macos::setup::uninstall(
        all,
        macos::setup::Opts {
            notify: s.notify,
            parent: s.parent,
        },
    )
}

#[cfg(target_os = "macos")]
fn update(check: bool, notify: bool) -> Result<(), String> {
    macos::setup::update(check, notify)
}

#[cfg(target_os = "macos")]
fn learn(clear: bool) -> Result<(), String> {
    common::learn_cmd(&macos::learn_file()?, clear)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn learn(_clear: bool) -> Result<(), String> {
    Err("cua chỉ hỗ trợ Windows và macOS".into())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn update(_check: bool, _notify: bool) -> Result<(), String> {
    run(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn run(_debug: bool) -> Result<(), String> {
    Err("cua chỉ hỗ trợ Windows và macOS".into())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn offer_install() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_error(_e: &str) {}

#[cfg(not(any(windows, target_os = "macos")))]
fn install(_s: Setup) -> Result<(), String> {
    run(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn uninstall(_all: bool, _s: Setup) -> Result<(), String> {
    run(false)
}
