param([string]$Exe, [string]$Log)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public UIntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public uint d; public uint f; public uint t; public UIntPtr e; }
  [StructLayout(LayoutKind.Explicit)] public struct U { [FieldOffset(0)] public KEYBDINPUT ki; [FieldOffset(0)] public MOUSEINPUT mi; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public U u; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] i, int cb);
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint c, uint t);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool f);
  [DllImport("user32.dll")] static extern IntPtr GetFocus();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW")] static extern IntPtr SendStr(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageTimeoutW")] static extern IntPtr GetStr(IntPtr h, uint m, IntPtr w, StringBuilder l, uint f, uint t, out IntPtr r);
  public static string Title() { var sb = new StringBuilder(512); GetWindowTextW(GetForegroundWindow(), sb, 512); return sb.ToString(); }
  public static IntPtr Focused() { var fg = GetForegroundWindow(); uint t = GetWindowThreadProcessId(fg, IntPtr.Zero); uint me = GetCurrentThreadId(); IntPtr f = IntPtr.Zero; if (AttachThreadInput(me, t, true)) { f = GetFocus(); AttachThreadInput(me, t, false); } return f; }
  static INPUT K(ushort vk, uint f) { var i = new INPUT(); i.type = 1; i.u.ki.wVk = vk; i.u.ki.wScan = (ushort)MapVirtualKeyW(vk, 0); i.u.ki.dwFlags = f; return i; }
  public static void Tap(ushort vk) {
    if (!Title().EndsWith(" - Notepad")) throw new Exception("foreground changed: " + Title());
    SendInput(2, new[] { K(vk, 0), K(vk, 2) }, Marshal.SizeOf(typeof(INPUT)));
  }
  public static void Put(IntPtr h, string t) { IntPtr r; SendStr(h, 0xC2, (IntPtr)1, t, 2, 200, out r); }
  public static void Clear(IntPtr h) { IntPtr r; SendMessageTimeoutW(h, 0xB1, IntPtr.Zero, (IntPtr)(-1), 2, 200, out r); SendStr(h, 0xC2, (IntPtr)1, "", 2, 200, out r); }
  public static string Text(IntPtr h) { IntPtr r; SendMessageTimeoutW(h, 0x0E, IntPtr.Zero, IntPtr.Zero, 2, 200, out r); int n = (int)r; var sb = new StringBuilder(n + 2); GetStr(h, 0x0D, (IntPtr)(n + 1), sb, 2, 200, out r); return sb.ToString(); }
}
"@
$env:CUA_TEST_INJECTED = "1"
$p = Start-Process $Exe -ArgumentList "--debug" -PassThru -RedirectStandardOutput $Log -WindowStyle Hidden
Start-Sleep -Milliseconds 800
Start-Process notepad.exe
Start-Sleep -Milliseconds 2000
if ([T]::Title() -notmatch 'Untitled - Notepad') { "DUNG: focus khong phai Notepad moi: $([T]::Title())"; Stop-Process -Id $p.Id -Force; exit 1 }
$h = [T]::Focused()
$cases = [ordered]@{
  "xin is " = "xin is "; "xin if " = "xin if "; "nawsng " = "nắng "; "truwowngf " = "trường ";
  "nguowif " = "người "; "vieetj nam " = "việt nam "; "ruowuj " = "rượu "; "text " = "text ";
  "cais bug as " = "cái bug á "; "cast as int " = "cast as int "; "hafm cos " = "hàm cos ";
  "create user " = "create user "
}
# Có emoji (2 đơn vị UTF-16) đứng trước: vị trí con trỏ phải tính theo UTF-16.
$emoji = [char]::ConvertFromUtf32(0x1F600) + " "
$emojiCases = [ordered]@{ "nawsng " = "nắng "; "xin is " = "xin is "; "truwowngf " = "trường " }
$fail = 0
try {
  foreach ($delay in 40, 20, 10) {
    foreach ($keys in $cases.Keys) {
      [T]::Clear($h); Start-Sleep -Milliseconds 300
      foreach ($ch in $keys.ToCharArray()) {
        $vk = if ($ch -eq ' ') { 0x20 } else { [int][char]::ToUpper($ch) }
        [T]::Tap([uint16]$vk)
        if ($delay -gt 0) { Start-Sleep -Milliseconds $delay }
      }
      Start-Sleep -Milliseconds 700
      $got = [T]::Text($h); $want = $cases[$keys]
      $ok = if ($got -eq $want) { "OK " } else { $fail++; "SAI" }
      "{0} delay={1,2}ms  {2,-12} -> [{3}]" -f $ok, $delay, $keys, $got
    }
  }
  foreach ($keys in $emojiCases.Keys) {
    [T]::Clear($h); Start-Sleep -Milliseconds 300
    [T]::Put($h, $emoji); Start-Sleep -Milliseconds 300
    foreach ($ch in $keys.ToCharArray()) {
      $vk = if ($ch -eq ' ') { 0x20 } else { [int][char]::ToUpper($ch) }
      [T]::Tap([uint16]$vk); Start-Sleep -Milliseconds 30
    }
    Start-Sleep -Milliseconds 700
    $got = [T]::Text($h); $want = $emoji + $emojiCases[$keys]
    $ok = if ($got -eq $want) { "OK " } else { $fail++; "SAI" }
    "{0} emoji        {1,-12} -> [{2}]" -f $ok, $keys, $got
  }
} catch { "DUNG GIUA CHUNG: $_" }
"so ca sai: $fail"
if ([T]::Title() -match 'Notepad') { [T]::Clear($h); Start-Sleep -Milliseconds 300; [System.Windows.Forms.SendKeys]::SendWait("^w") }
Stop-Process -Id $p.Id -Force
"foreground: $([T]::Title())"
