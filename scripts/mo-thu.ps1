# Mở app, chụp cửa sổ, đóng bằng nút X và kiểm tra app tự thoát. Chỉ dùng trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Native {
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
}
"@
New-Item $Out -ItemType Directory -Force | Out-Null
$app = Start-Process (Resolve-Path $Exe).Path -PassThru
try {
    for ($i = 0; $i -lt 100 -and $app.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 100; $app.Refresh() }
    if ($app.MainWindowHandle -eq 0) { throw "Không thấy cửa sổ" }
    if ($app.MainWindowTitle -ne "QCfile") { throw "Tiêu đề lạ: $($app.MainWindowTitle)" }
    Start-Sleep -Seconds 1
    $rect = New-Object Native+Rect
    [Native]::GetWindowRect($app.MainWindowHandle, [ref]$rect) | Out-Null
    $image = New-Object Drawing.Bitmap ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top)
    $graphics = [Drawing.Graphics]::FromImage($image)
    $dc = $graphics.GetHdc()
    [Native]::PrintWindow($app.MainWindowHandle, $dc, 2) | Out-Null
    $graphics.ReleaseHdc($dc)
    $image.Save((Join-Path (Resolve-Path $Out) "cua-so.png"))
    $app.Refresh()
    "Cỡ exe: {0:N0} KB. RAM riêng: {1:N1} MB" -f ((Get-Item $Exe).Length / 1KB), ($app.PrivateMemorySize64 / 1MB)
    $app.CloseMainWindow() | Out-Null
    if (-not $app.WaitForExit(5000)) { throw "Đóng cửa sổ mà app không thoát" }
    if ($app.ExitCode -ne 0) { throw "Mã thoát $($app.ExitCode)" }
} finally {
    if (-not $app.HasExited) { $app.Kill() }
}
