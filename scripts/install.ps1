# Cài CuaKey (cua): tải cua.exe bản mới nhất từ GitHub Releases rồi chạy `cua install`.
#   irm https://raw.githubusercontent.com/truongletann/cuakey/main/scripts/install.ps1 | iex
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$url = 'https://github.com/truongletann/cuakey/releases/latest/download/cua.exe'
$tmp = Join-Path $env:TEMP ("cua-setup-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
$exe = Join-Path $tmp 'cua.exe'

Write-Host "Đang tải $url ..."
Invoke-WebRequest -Uri $url -OutFile $exe -UseBasicParsing
Unblock-File $exe

Write-Host "Đang cài (Windows sẽ hỏi quyền Admin một lần)..."
# cua.exe là app GUI: phải chờ bằng Start-Process -Wait mới lấy được mã thoát.
$p = Start-Process -FilePath $exe -ArgumentList 'install' -Wait -PassThru -NoNewWindow
$code = $p.ExitCode
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue

if ($code -eq 0) {
    Write-Host "Xong! Icon V ở khay hệ thống. Ctrl+Shift để chuyển Anh/Việt." -ForegroundColor Green
    Write-Host "Mở cửa sổ PowerShell mới để dùng lệnh 'cua' (vd. cua --debug, cua uninstall --all)."
} else {
    # Không dùng 'exit': script chạy qua 'irm | iex' sẽ đóng luôn cửa sổ PowerShell.
    Write-Host "Cài đặt thất bại (mã $code)." -ForegroundColor Red
}
