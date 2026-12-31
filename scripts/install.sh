#!/bin/sh
# Cài CuaKey (cua) trên macOS: tải cua-macos-universal bản mới nhất từ GitHub Releases rồi chạy `cua install`.
#   curl -fsSL https://raw.githubusercontent.com/truongletann/cuakey/main/scripts/install.sh | sh
set -eu

if [ "$(uname -s)" != "Darwin" ]; then
    printf '%s\n' "Script này chỉ dành cho macOS. Trên Windows hãy dùng scripts/install.ps1." >&2
    exit 1
fi

url="https://github.com/truongletann/cuakey/releases/latest/download/cua-macos-universal"
tmp="$(mktemp -d)"
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM
bin="$tmp/cua"

printf 'Đang tải %s ...\n' "$url"
curl -fsSL "$url" -o "$bin"

xattr -d com.apple.quarantine "$bin" 2>/dev/null || true
chmod +x "$bin"

printf '%s\n' "Đang cài CuaKey vào ~/Applications/CuaKey.app ..."
"$bin" install

printf '\n%s\n' "Xong! Icon V ở Menu Bar. Nhấn thả Cmd+Shift để chuyển Anh/Việt."
printf '%s\n' "Nếu macOS yêu cầu quyền Accessibility, bật CuaKey trong System Settings -> Privacy & Security -> Accessibility."
printf '%s\n' "Các lệnh CLI: cua --debug, cua update, cua learn, cua uninstall --all."
