# Bấm thử các tính năng xem và sắp xếp trên app thật. Có xóa file và dọn Thùng rác: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type -AssemblyName System.Drawing, System.IO.Compression
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Tn {
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, IntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] public static extern IntPtr SendText(IntPtr w, uint m, IntPtr a, string text);
    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] public static extern IntPtr GetText(IntPtr w, uint m, IntPtr a, StringBuilder text);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    public static string Text(IntPtr w) { var b = new StringBuilder(4000); GetText(w, 13, (IntPtr)4000, b); return b.ToString(); }
}
"@
New-Item $Out -ItemType Directory -Force | Out-Null
$shots = (Resolve-Path $Out).Path
$exePath = (Resolve-Path $Exe).Path
$root = Join-Path $env:RUNNER_TEMP "tinh-nang"
$env:QCFILE_DU_LIEU = Join-Path $root "du-lieu"
$folder = Join-Path $root "thu"
$settings = Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt"
New-Item $env:QCFILE_DU_LIEU, (Join-Path $folder "Kho\Trong") -ItemType Directory -Force | Out-Null

function Child([string]$Class, [IntPtr]$Parent = $script:main) { [Tn]::FindWindowEx($Parent, [IntPtr]::Zero, $Class, [NullString]::Value) }
function Status { [Tn]::Text((Child "msctls_statusbar32")) }
function Title { [Tn]::Text($script:main) }
function Count { [int][Tn]::Send((Child "SysListView32"), 0x1004, [IntPtr]0, [IntPtr]0) }
function Shot([string]$Name, [IntPtr]$Window = $script:main) {
    $area = New-Object Tn+Rect
    [Tn]::GetWindowRect($Window, [ref]$area) | Out-Null
    $image = New-Object Drawing.Bitmap ([Math]::Max(1, $area.Right - $area.Left)), ([Math]::Max(1, $area.Bottom - $area.Top))
    $graphics = [Drawing.Graphics]::FromImage($image)
    $dc = $graphics.GetHdc(); [Tn]::PrintWindow($Window, $dc, 2) | Out-Null; $graphics.ReleaseHdc($dc)
    $image.Save((Join-Path $shots $Name))
    $image
}
# Số điểm ảnh đỏ, và độ sáng hay gặp nhất, trong khung của một control.
function Look([IntPtr]$Control, [IntPtr]$Window = $script:main) {
    $image = Shot "tn-tam.png" $Window
    $frame = New-Object Tn+Rect; $area = New-Object Tn+Rect
    [Tn]::GetWindowRect($Window, [ref]$frame) | Out-Null; [Tn]::GetWindowRect($Control, [ref]$area) | Out-Null
    $red = 0; $levels = @{}
    for ($y = $area.Top - $frame.Top + 2; $y -lt $area.Bottom - $frame.Top - 2; $y += 3) {
        for ($x = $area.Left - $frame.Left + 2; $x -lt $area.Right - $frame.Left - 2; $x += 3) {
            $color = $image.GetPixel($x, $y)
            if ($color.R -gt 190 -and $color.G -lt 60 -and $color.B -lt 60) { $red++ }
            $levels[[int]($color.GetBrightness() * 255)]++
        }
    }
    $image.Dispose()
    @{ Red = $red; Back = ($levels.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1).Key }
}
function Wait-For([string]$What, [scriptblock]$Test, [int]$Seconds = 12) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $Test)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) {
            (Shot "tn-loi.png").Dispose()
            Get-ChildItem $folder -Recurse | ForEach-Object { "   có: $($_.FullName)" } | Out-Host
            throw "Không thấy: $What. Trạng thái: $(Status) / $(Title) / $(Count) dòng"
        }
        Start-Sleep -Milliseconds 40
    }
    "ĐẠT | $What ($([int]$clock.ElapsedMilliseconds) ms)" | Out-Host
}
function Press([byte[]]$Keys) {
    if ([Tn]::FindWindow("QCfileBatch", [NullString]::Value) -eq [IntPtr]::Zero -and -not $script:inMenu) { [Tn]::SetForegroundWindow($script:main) | Out-Null }
    foreach ($key in $Keys) { [Tn]::keybd_event($key, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 15 }
    [array]::Reverse($Keys)
    foreach ($key in $Keys) { [Tn]::keybd_event($key, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 15 }
    Start-Sleep -Milliseconds 100
}
function Write-Keys([string]$Text) { foreach ($letter in $Text.ToUpper().ToCharArray()) { Press @([byte]$letter) } }
function Find([string]$Text) { Start-Sleep -Milliseconds 1300; Write-Keys $Text; Start-Sleep -Milliseconds 100 }
function Command([int]$Index) { [Tn]::PostMessageW($script:main, 0x111, [IntPtr](100 + $Index), [IntPtr]0) | Out-Null }
function Open([string]$Path, [string]$More = "") {
    "che-do-thu=khong`r`ncua-so=0 0 1000 640`r`n$More" | Set-Content $settings -NoNewline -Encoding utf8
    $script:app = Start-Process $exePath -ArgumentList "`"$Path`"" -PassThru
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($script:app.MainWindowHandle -eq 0) { if ($clock.Elapsed.TotalSeconds -gt 15) { throw "Không thấy cửa sổ" }; Start-Sleep -Milliseconds 20; $script:app.Refresh() }
    $script:main = $script:app.MainWindowHandle
}
function Close {
    $script:app.CloseMainWindow() | Out-Null
    if (-not $script:app.WaitForExit(8000)) { throw "Đóng cửa sổ mà app không thoát" }
    if ($script:app.ExitCode -ne 0) { throw "Mã thoát $($script:app.ExitCode)" }
}
function Drag-By([int]$X, [int]$Y, [int]$By) {
    [Tn]::SetForegroundWindow($script:main) | Out-Null
    [Tn]::SetCursorPos($X, $Y) | Out-Null; Start-Sleep -Milliseconds 60
    [Tn]::mouse_event(2, 0, 0, 0, [IntPtr]0); Start-Sleep -Milliseconds 60
    foreach ($step in 1..5) { [Tn]::SetCursorPos($X + $By * $step / 5, $Y) | Out-Null; [Tn]::mouse_event(1, 0, 0, 0, [IntPtr]0); Start-Sleep -Milliseconds 30 }
    [Tn]::mouse_event(4, 0, 0, 0, [IntPtr]0); Start-Sleep -Milliseconds 200
}
function Area([IntPtr]$Window) { $area = New-Object Tn+Rect; [Tn]::GetWindowRect($Window, [ref]$area) | Out-Null; $area }

$failed = @()
# Chạy từng phần riêng: một phần lỗi thì các phần sau vẫn chạy.
function Part([string]$Name, [scriptblock]$Steps) {
    try { . $Steps; Close } catch {
        "LỖI | ${Name}: $_ $($_.InvocationInfo.PositionMessage)" | Out-Host
        $script:failed += $Name
        $script:inMenu = $false
        if (-not $script:app.HasExited) { $script:app.Kill(); $script:app.WaitForExit() }
    }
}
try {
    foreach ($name in "do1", "do2", "do3") {
        $image = New-Object Drawing.Bitmap 400, 300
        $graphics = [Drawing.Graphics]::FromImage($image); $graphics.Clear([Drawing.Color]::Red); $graphics.Dispose()
        $image.Save((Join-Path $folder "$name.png"), [Drawing.Imaging.ImageFormat]::Png); $image.Dispose()
    }
    "Tiền điện tháng Ba" | Set-Content (Join-Path $folder "ghi.txt") -Encoding utf8
    '{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0 chu trong rtf\par}' | Set-Content (Join-Path $folder "van.rtf") -Encoding ascii
    $stream = [IO.File]::Create((Join-Path $folder "word.docx"))
    $zip = New-Object IO.Compression.ZipArchive $stream, ([IO.Compression.ZipArchiveMode]::Create)
    $writer = New-Object IO.StreamWriter $zip.CreateEntry("word/document.xml").Open()
    $writer.Write("<w:p><w:t>Trong file Word</w:t></w:p>"); $writer.Dispose(); $zip.Dispose(); $stream.Dispose()

    # Lưới có hình thu nhỏ.
    Part "lưới" {
        Open $folder
        $list = Child "SysListView32"
        Wait-For "mở thư mục thử" { (Status) -like "7 mục*" }
        $before = (Look $list).Red
        Command 47
        Wait-For "chuyển sang lưới" { [int][Tn]::Send($list, 0x108F, [IntPtr]0, [IntPtr]0) -ne 1 }
        Wait-For "lưới hiện hình thật của ảnh" { (Look $list).Red -gt 3000 }
        "ĐO | điểm đỏ trước $before, sau $((Look $list).Red)" | Out-Host
        (Shot "luoi-lon.png").Dispose()
        Command 46
        Start-Sleep -Milliseconds 600
        Wait-For "lưới vừa cũng có hình" { (Look $list).Red -gt 900 }
        (Shot "luoi-vua.png").Dispose()
        Command 40
        Wait-For "về lại danh sách" { [int][Tn]::Send($list, 0x108F, [IntPtr]0, [IntPtr]0) -eq 1 -and (Look $list).Red -lt 900 }
    }

    # Khung xem trước.
    Part "xem trước" {
        Open $folder
        Wait-For "mở thư mục thử" { (Status) -like "7 mục*" }
        $pane = Child "QCfilePreview"
        Press @(18, 80)
        Wait-For "Alt+P mở khung xem trước" { [Tn]::IsWindowVisible($pane) }
        Find "do1"
        Wait-For "xem trước ảnh" { (Look $pane).Red -gt 2000 }
        (Shot "xem-truoc-anh.png").Dispose()
        $text = Child "Edit" $pane; $hosted = Child "Static" $pane
        Find "ghi"
        Wait-For "xem trước file chữ" { [Tn]::IsWindowVisible($text) -and [Tn]::Text($text).Trim() -eq "Tiền điện tháng Ba" }
        Find "word"
        Wait-For "xem trước Word khi máy không có Office" { [Tn]::IsWindowVisible($hosted) -or [Tn]::Text($text).Trim() -eq "Trong file Word" }
        (Shot "xem-truoc-word.png").Dispose()
        Find "van"
        Wait-For "xem trước RTF" { ([Tn]::IsWindowVisible($hosted) -and [Tn]::FindWindowEx($hosted, [IntPtr]::Zero, [NullString]::Value, [NullString]::Value) -ne [IntPtr]::Zero) -or [Tn]::Text($text) -like "*chu trong rtf*" }
        Start-Sleep -Milliseconds 700
        (Shot "xem-truoc-rtf.png").Dispose()
        $spot = Area $pane
        $screen = New-Object Drawing.Bitmap ($spot.Right - $spot.Left), 120
        $graphics = [Drawing.Graphics]::FromImage($screen); $graphics.CopyFromScreen($spot.Left, $spot.Top, 0, 0, $screen.Size)
        $dark = 0; for ($y = 4; $y -lt 116; $y++) { for ($x = 4; $x -lt $screen.Width - 4; $x++) { if ($screen.GetPixel($x, $y).GetBrightness() -lt 0.4) { $dark++ } } }
        "ĐO | RTF do bộ xem trước của Windows vẽ: $([Tn]::IsWindowVisible($hosted)), điểm chữ đậm: $dark" | Out-Host
        if ($dark -lt 20) { throw "Khung xem trước RTF trống" }
        # Đang xem trước vẫn đổi tên được file.
        Press @(113); Write-Keys "vanmoi"; Press @(13)
        Wait-For "đổi tên file đang xem trước" { Test-Path (Join-Path $folder "VANMOI.rtf") }
        Press @(17, 90)
        Wait-For "trả tên cũ" { Test-Path (Join-Path $folder "van.rtf") }
    }

    # Kéo khe đổi độ rộng, và nhớ cho lần sau.
    Part "kéo khe" {
        Open $folder "xem-truoc=co`r`n"
        Wait-For "mở thư mục thử" { (Status) -like "7 mục*" }
        $tree = Child "SysTreeView32"; $pane = Child "QCfilePreview"
        $side = Area $tree
        Drag-By ($side.Right + 2) ($side.Top + 200) 80
        $wider = Area $tree
        "ĐO | cột trái $($side.Right - $side.Left) thành $($wider.Right - $wider.Left)" | Out-Host
        if ([Math]::Abs($wider.Right - $side.Right - 80) -gt 12) { throw "Kéo khe không đổi độ rộng cột trái" }
        $old = Area $pane
        Drag-By ($old.Left - 2) ($old.Top + 200) -60
        $new = Area $pane
        if ([Math]::Abs($old.Left - $new.Left - 60) -gt 12) { throw "Kéo khe không đổi độ rộng khung xem trước: $($old.Left) thành $($new.Left)" }
        "ĐẠT | kéo khe đổi độ rộng hai bên" | Out-Host
        Press @(18, 80)
        Wait-For "Alt+P tắt khung xem trước" { -not [Tn]::IsWindowVisible($pane) }
    }

    # Đổi tên nhiều file.
    Part "đổi tên nhiều" {
        Open $folder
        Wait-For "mở thư mục thử" { (Status) -like "7 mục*" }
        Find "do1"
        Press @(16, 40); Press @(16, 40)
        Press @(113)
        Wait-For "F2 với nhiều file mở bảng đổi tên" { [Tn]::FindWindow("QCfileBatch", [NullString]::Value) -ne [IntPtr]::Zero }
        $box = [Tn]::FindWindow("QCfileBatch", [NullString]::Value)
        $way = Child "ComboBox" $box
        [Tn]::Send($way, 0x14E, [IntPtr]1, [IntPtr]0) | Out-Null
        [Tn]::Send($box, 0x111, [IntPtr](1 -shl 16 -bor 10), $way) | Out-Null
        $first = Child "Edit" $box; $second = [Tn]::FindWindowEx($box, $first, "Edit", [NullString]::Value)
        if ([Tn]::Text($first) -ne "do") { throw "Gợi ý tên sai: $([Tn]::Text($first))" }
        [Tn]::SendText($first, 12, [IntPtr]0, "Đà Lạt") | Out-Null
        [Tn]::SendText($second, 12, [IntPtr]0, "08") | Out-Null
        (Shot "doi-ten-nhieu.png" $box).Dispose()
        $yes = [Tn]::FindWindowEx($box, [IntPtr]::Zero, "Button", "Đổi tên")
        [Tn]::PostMessageW($yes, 0xF5, [IntPtr]0, [IntPtr]0) | Out-Null
        Wait-For "đổi tên ba file kèm số" { @("08", "09", "10" | Where-Object { Test-Path (Join-Path $folder "Đà Lạt $_.png") }).Count -eq 3 }
        if ([Tn]::FindWindow("QCfileBatch", [NullString]::Value) -ne [IntPtr]::Zero) { throw "Bảng đổi tên chưa đóng" }
        Start-Sleep -Milliseconds 500
        Press @(17, 90)
        Wait-For "một lần Ctrl+Z trả cả ba tên" { @("do1", "do2", "do3" | Where-Object { Test-Path (Join-Path $folder "$_.png") }).Count -eq 3 }
    }

    # Tìm theo nội dung, bằng menu của nút Lọc.
    Part "tìm nội dung" {
        Open $folder
        Wait-For "mở thư mục thử" { (Status) -like "7 mục*" }
        $button = [Tn]::FindWindowEx($script:main, [IntPtr]::Zero, "Button", "Lọc ▾")
        "chu Dien trong con" | Set-Content (Join-Path $folder "Kho\Trong\sau.txt")
        Start-Sleep -Milliseconds 500
        [Tn]::PostMessageW($button, 0xF5, [IntPtr]0, [IntPtr]0) | Out-Null
        $script:inMenu = $true
        Wait-For "nút Lọc mở menu" { $menu = [Tn]::FindWindow("#32768", $null); $menu -ne [IntPtr]::Zero -and [Tn]::IsWindowVisible($menu) }
        Press @(40); Press @(13)
        $script:inMenu = $false
        Press @(17, 70); Write-Keys "dien"
        Wait-For "tìm trong nội dung, cả thư mục con" { (Status) -like "2 mục*" }
        Start-Sleep -Milliseconds 700
        (Shot "tim-noi-dung.png").Dispose()
        Press @(27)
        Wait-For "Esc trả lại danh sách" { (Status) -like "7 mục*" }
    }

    # This PC, cây thư mục.
    Part "This PC" {
        Open "::may-tinh"
        Wait-For "mở This PC trong app" { (Title) -like "This PC*" -and (Count) -ge 1 }
        (Shot "this-pc.png").Dispose()
        Press @(36); Press @(13)
        Wait-For "Enter vào ổ đĩa" { (Title) -notlike "This PC*" -and (Count) -gt 3 }
        Press @(18, 38)
        Wait-For "Alt+lên từ ổ đĩa về This PC" { (Title) -like "This PC*" }
        $tree = Child "SysTreeView32"
        $before = [int][Tn]::Send($tree, 0x1105, [IntPtr]0, [IntPtr]0)
        # Tìm mục đầu tiên có thể bung ra: thử từng mục đang thấy.
        $item = [Tn]::Send($tree, 0x110A, [IntPtr]5, [IntPtr]0)
        while ($item -ne [IntPtr]::Zero) {
            [Tn]::Send($tree, 0x1102, [IntPtr]2, $item) | Out-Null
            $item = [Tn]::Send($tree, 0x110A, [IntPtr]6, $item)
        }
        Wait-For "bung thư mục con ở cột trái" { [int][Tn]::Send($tree, 0x1105, [IntPtr]0, [IntPtr]0) -gt $before + 3 }
        (Shot "cay-thu-muc.png").Dispose()
        "ĐO | cột trái có $before mục, bung ra có $([int][Tn]::Send($tree, 0x1105, [IntPtr]0, [IntPtr]0))" | Out-Host
    }

    # Thùng rác.
    Part "Thùng rác" {
        Clear-RecycleBin -Force -ErrorAction SilentlyContinue
        Open $folder
        Wait-For "mở lại thư mục thử" { (Status) -like "7 mục*" }
        Find "do1"; Press @(46)
        Wait-For "xóa do1" { -not (Test-Path (Join-Path $folder "do1.png")) }
        Start-Sleep -Milliseconds 300
        Find "do2"; Press @(46)
        Wait-For "xóa do2" { -not (Test-Path (Join-Path $folder "do2.png")) }
        Close
        Open "::thung-rac"
        Wait-For "mở Thùng rác trong app" { (Title) -like "Thùng rác*" -and (Count) -eq 2 }
        (Shot "thung-rac.png").Dispose()
        Find "do1"
        Command 50
        Wait-For "khôi phục đúng chỗ cũ" { Test-Path (Join-Path $folder "do1.png") }
        Wait-For "Thùng rác còn một mục" { (Count) -eq 1 }
        Command 51
        Wait-For "dọn sạch thì hỏi trước" { [Tn]::FindWindow("#32770", "QCfile") -ne [IntPtr]::Zero }
        $ask = [Tn]::FindWindow("#32770", "QCfile")
        [Tn]::PostMessageW($ask, 0x466, [IntPtr]101, [IntPtr]0) | Out-Null
        Start-Sleep -Milliseconds 800
        if ((Count) -ne 1) { throw "Bấm Không mà vẫn dọn" }
        Command 51
        Wait-For "hỏi lại lần nữa" { [Tn]::FindWindow("#32770", "QCfile") -ne [IntPtr]::Zero }
        [Tn]::PostMessageW([Tn]::FindWindow("#32770", "QCfile"), 0x466, [IntPtr]100, [IntPtr]0) | Out-Null
        Wait-For "dọn sạch Thùng rác" { (Count) -eq 0 }
    }

    # Thêm cột, chia nhóm, và giao diện tối.
    Part "cột, nhóm, tối" {
        $personal = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
        New-Item $personal -Force | Out-Null
        Set-ItemProperty $personal AppsUseLightTheme 0 -Type DWord
        Open $folder "nhom-theo=loai`r`ncot-hien=ngay loai co tao ngang-doc`r`nxem-truoc=co`r`n"
        # Sáu mục, thêm tiêu đề: Thư mục, và từng loại file.
        Wait-For "chia nhóm theo loại" { (Status) -like "6 mục*" -and (Count) -ge 9 }
        $header = Child "SysHeader32" (Child "SysListView32")
        if ([int][Tn]::Send($header, 0x1200, [IntPtr]0, [IntPtr]0) -ne 6) { throw "Thiếu cột" }
        Press @(17, 65)
        Start-Sleep -Milliseconds 900
        if ((Status) -notlike "*6 mục*") { throw "Chọn hết không đúng: $(Status)" }
        (Shot "nhom-toi.png").Dispose()
        Find "ghi"
        $pane = Child "QCfilePreview"
        Wait-For "xem trước khi mở lại app" { [Tn]::IsWindowVisible((Child "Edit" $pane)) }
        $dark = (Look $pane).Back, (Look (Child "SysListView32")).Back
        Press @(17, 65); Press @(113)
        Wait-For "bảng đổi tên lúc tối" { [Tn]::FindWindow("QCfileBatch", [NullString]::Value) -ne [IntPtr]::Zero }
        $box = [Tn]::FindWindow("QCfileBatch", [NullString]::Value)
        Start-Sleep -Milliseconds 400
        (Shot "doi-ten-toi.png" $box).Dispose()
        $dark += (Look (Child "SysListView32" $box) $box).Back, (Look (Child "Edit" $box) $box).Back, (Look (Child "ComboBox" $box) $box).Back
        "ĐO | nền lúc tối: khung xem trước, danh sách, bảng đổi tên, ô gõ, ô chọn = $dark" | Out-Host
        if ($dark | Where-Object { $_ -gt 110 }) { throw "Có phần vẫn sáng khi Windows tối" }
        Press @(27)
        Wait-For "Esc đóng bảng đổi tên" { [Tn]::FindWindow("QCfileBatch", [NullString]::Value) -eq [IntPtr]::Zero }
        Set-ItemProperty $personal AppsUseLightTheme 1 -Type DWord
        Close
        $saved = Get-Content $settings -Raw
        if ($saved -notlike "*nhom-theo=loai*" -or $saved -notlike "*xem-truoc=co*") { throw "Không nhớ cách xem: $saved" }
        "ĐẠT | nhớ cột, nhóm, khung xem trước" | Out-Host
    }
    if ($failed) { throw "Lỗi ở: $($failed -join ", ")" }
} finally {
    if ($script:app -and -not $script:app.HasExited) { $script:app.Kill() }
}
