param([string]$Exe, [string]$Log, [string]$Ctl = "TextBox", [int]$Delay = 15)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Kb {
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public UIntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public uint d; public uint f; public uint t; public UIntPtr e; }
  [StructLayout(LayoutKind.Explicit)] public struct U { [FieldOffset(0)] public KEYBDINPUT ki; [FieldOffset(0)] public MOUSEINPUT mi; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public U u; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int cb);
  [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint c, uint t);
  static INPUT K(ushort vk, uint flags) { var i = new INPUT(); i.type = 1; i.u.ki.wVk = vk; i.u.ki.wScan = (ushort)MapVirtualKeyW(vk, 0); i.u.ki.dwFlags = flags; return i; }
  // Gõ từng phím như người thật: mỗi phím 1 lần SendInput (down+up).
  public static void CtrlShift() { SendInput(4, new[] { K(0xA2, 0), K(0xA0, 0), K(0xA0, 2), K(0xA2, 2) }, Marshal.SizeOf(typeof(INPUT))); }
  public static void Tap(ushort vk) { SendInput(2, new[] { K(vk, 0), K(vk, 2) }, Marshal.SizeOf(typeof(INPUT))); }
}
"@
function Type-Keys($text) {
  foreach ($ch in $text.ToCharArray()) {
    $vk = if ($ch -eq ' ') { 0x20 } else { [int][char]::ToUpper($ch) }
    [Kb]::Tap([uint16]$vk)
    if ($Delay -gt 0) { Start-Sleep -Milliseconds $Delay }; [System.Windows.Forms.Application]::DoEvents()
  }
}
$env:CUA_TEST_INJECTED = "1"
$p = Start-Process $Exe -ArgumentList "--debug" -PassThru -RedirectStandardOutput $Log -WindowStyle Hidden
Start-Sleep -Milliseconds 800
$f = New-Object System.Windows.Forms.Form; $f.Width = 320; $f.Height = 80; $f.TopMost = $true
$c = New-Object "System.Windows.Forms.$Ctl"; $c.Dock = 'Fill'; $f.Controls.Add($c)
$null = $f.Show(); $null = $f.Activate(); $null = $c.Focus()
for ($i = 0; $i -lt 10; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 }
[Kb]::CtrlShift(); for ($i = 0; $i -lt 5; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 }
foreach ($case in @("xin if ", "xin is ", "vieetj nam ", "text ", "hoaf binhf ", "cais bug as ", "cast as int ", "hafm cos ", "create user ")) {
  $c.Text = ""; [System.Windows.Forms.Application]::DoEvents()
  Type-Keys $case
  for ($i = 0; $i -lt 10; $i++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 30 }
  "{0,-14} -> [{1}]" -f $case, $c.Text
}
$null = $f.Close()
Stop-Process -Id $p.Id -Force
