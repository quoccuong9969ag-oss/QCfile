# Mở app thật, bấm phím như người dùng, rồi xem ổ đĩa có đúng không. Có xóa file: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Win {
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr w, StringBuilder text, int size);
    // Mọi cửa sổ của một tiến trình, để biết nó còn chờ gì.
    public static string WindowsOf(uint process) {
        var all = new StringBuilder(); IntPtr w = IntPtr.Zero;
        while ((w = FindWindowEx(IntPtr.Zero, w, null, null)) != IntPtr.Zero) {
            uint owner; uint thread = GetWindowThreadProcessId(w, out owner);
            if (owner != process) continue;
            var name = new StringBuilder(200); GetClassNameW(w, name, 200);
            var title = new StringBuilder(200); GetWindowTextW(w, title, 200);
            all.Append(" [" + name + " '" + title + "' luồng " + thread + (IsWindowVisible(w) ? " HIỆN]" : "]"));
        }
        return all.ToString();
    }
    [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr menu, uint index, uint flags);
    [DllImport("user32.dll")] public static extern IntPtr GetSubMenu(IntPtr menu, int index);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetMenuStringW(IntPtr menu, uint index, StringBuilder text, int size, uint flags);
    public static string[] Items(IntPtr menu) {
        var items = new string[Math.Max(0, GetMenuItemCount(menu))];
        for (int i = 0; i < items.Length; i++) {
            var b = new StringBuilder(300); GetMenuStringW(menu, (uint)i, b, 300, 0x400);
            items[i] = b.ToString().Replace("&", "") + (GetSubMenu(menu, i) != IntPtr.Zero ? " >" : "");
        }
        return items;
    }
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr w, uint m, IntPtr size, StringBuilder text);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr w, StringBuilder text, int size);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, string text);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    public static string Text(IntPtr w) { var b = new StringBuilder(600); SendMessageW(w, 13, (IntPtr)600, b); return b.ToString(); }
}
"@
New-Item $Out -ItemType Directory -Force | Out-Null
$exePath = (Resolve-Path $Exe).Path
$root = Join-Path $env:RUNNER_TEMP "bam-thu"
$env:QCFILE_DU_LIEU = Join-Path $root "du-lieu"
$folder = Join-Path $root "thu"
$other = Join-Path $folder "Kho"
New-Item $env:QCFILE_DU_LIEU, $other -ItemType Directory -Force | Out-Null
"che-do-thu=co`r`nthu-muc-thu=$folder`r`n" | Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8

$script:app = $null
function Status { [Win]::Text([Win]::FindWindowEx($script:app.MainWindowHandle, [IntPtr]::Zero, "msctls_statusbar32", $null)) }
function Wait-For([string]$What, [scriptblock]$Test, [int]$Seconds = 15) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $Test)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) {
            Save-Shot "loi.png"
            Get-ChildItem $folder -Recurse | ForEach-Object { "   có: $($_.FullName)" } | Out-Host
            throw "Không thấy: $What. Trạng thái: $(Status)"
        }
        Start-Sleep -Milliseconds 20
    }
    "ĐẠT | $What ($([int]$clock.ElapsedMilliseconds) ms)" | Out-Host
}
function Save-Shot([string]$Name) {
    $rect = New-Object Win+Rect
    [Win]::GetWindowRect($script:app.MainWindowHandle, [ref]$rect) | Out-Null
    $image = New-Object Drawing.Bitmap ([Math]::Max(1, $rect.Right - $rect.Left)), ([Math]::Max(1, $rect.Bottom - $rect.Top))
    $graphics = [Drawing.Graphics]::FromImage($image)
    $dc = $graphics.GetHdc()
    [Win]::PrintWindow($script:app.MainWindowHandle, $dc, 2) | Out-Null
    $graphics.ReleaseHdc($dc)
    $image.Save((Join-Path (Resolve-Path $Out) $Name))
}
function Press([byte[]]$Keys) {
    [Win]::SetForegroundWindow($script:app.MainWindowHandle) | Out-Null
    foreach ($key in $Keys) { [Win]::keybd_event($key, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 15 }
    [array]::Reverse($Keys)
    foreach ($key in $Keys) { [Win]::keybd_event($key, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 15 }
    Start-Sleep -Milliseconds 120
}
function Send-Text([string]$Text) { foreach ($letter in $Text.ToUpper().ToCharArray()) { Press @([byte]$letter) } }
# Gõ tên để nhảy tới một dòng. Danh sách nhớ các chữ vừa gõ trong một giây, nên phải chờ.
function Find([string]$Text) { Start-Sleep -Milliseconds 1300; Send-Text $Text }
function Open([string]$Path) {
    $script:clock = [Diagnostics.Stopwatch]::StartNew()
    $script:app = Start-Process $exePath -ArgumentList "`"$Path`"" -PassThru
    while ($script:app.MainWindowHandle -eq 0) {
        if ($script:clock.Elapsed.TotalSeconds -gt 15) { throw "Không thấy cửa sổ" }
        Start-Sleep -Milliseconds 5; $script:app.Refresh()
    }
}
function Close {
    $script:app.CloseMainWindow() | Out-Null
    if (-not $script:app.WaitForExit(8000)) { throw "Đóng cửa sổ mà app không thoát" }
    if ($script:app.ExitCode -ne 0) { throw "Mã thoát $($script:app.ExitCode)" }
}
$Enter = 13; $Back = 8; $Delete = 46; $F2 = 113; $Ctrl = 17; $Shift = 16; $Escape = 27

try {
    1..3 | ForEach-Object { "noi dung $_" | Set-Content (Join-Path $folder "alpha$_.txt") }
    "giu lai" | Set-Content (Join-Path $folder "beta.txt")
    $a1 = Join-Path $folder "alpha1.txt"
    Open $folder
    Wait-For "danh sách hiện 5 mục" { (Status) -like "5 mục*" }
    Start-Sleep -Milliseconds 500
    Save-Shot "danh-sach.png"

    Find "alpha1"
    Press @($Delete)
    Wait-For "Delete đưa file vào Thùng rác" { -not (Test-Path $a1) }
    Wait-For "danh sách tự cập nhật" { (Status) -like "4 mục*" }
    if ((Get-ChildItem $folder -File).Count -ne 3) { throw "Xóa nhầm file" }
    Press @($Ctrl, 90)
    Wait-For "Ctrl+Z lấy lại file" { Test-Path $a1 }
    if ((Get-Content $a1) -ne "noi dung 1") { throw "Nội dung sai sau khi lấy lại" }
    Wait-For "danh sách có lại 5 mục" { (Status) -like "5 mục*" }

    Find "beta"
    Press @($F2)
    Send-Text "gamma"
    Press @($Enter)
    Wait-For "F2 đổi phần tên, giữ đuôi" { Test-Path (Join-Path $folder "GAMMA.txt") }
    Press @($Ctrl, 90)
    Wait-For "Ctrl+Z trả tên cũ" { Test-Path (Join-Path $folder "beta.txt") }

    Press @($Ctrl, $Shift, 78)
    Wait-For "Ctrl+Shift+N tạo thư mục" { Test-Path (Join-Path $folder "Thư mục mới") }
    Start-Sleep -Milliseconds 700
    Send-Text "moi"
    Press @($Enter)
    Wait-For "đặt tên ngay cho thư mục vừa tạo" { Test-Path (Join-Path $folder "moi") }
    Start-Sleep -Milliseconds 500

    Find "alpha2"
    Press @($Ctrl, 67)
    Find "kho"
    Press @($Enter)
    Wait-For "Enter mở thư mục Kho" { (Status) -like "0 mục*" }
    Press @($Ctrl, 86)
    Wait-For "Ctrl+C rồi Ctrl+V chép file" { Test-Path (Join-Path $other "alpha2.txt") }
    if (-not (Test-Path (Join-Path $folder "alpha2.txt"))) { throw "Chép mà mất bản gốc" }
    Wait-For "chép xong" { (Status) -like "1 mục*" }
    Press @($Back)
    Wait-For "Backspace về thư mục cha" { (Status) -like "6 mục*" }
    Find "alpha3"
    Press @($Ctrl, 88)
    Find "kho"
    Press @($Enter)
    Wait-For "vào lại Kho" { (Status) -like "1 mục*" }
    Press @($Ctrl, 86)
    Wait-For "Ctrl+X rồi Ctrl+V chuyển file" { (Test-Path (Join-Path $other "alpha3.txt")) -and -not (Test-Path (Join-Path $folder "alpha3.txt")) }
    if ((Get-Content (Join-Path $other "alpha3.txt")) -ne "noi dung 3") { throw "Nội dung sai sau khi chuyển" }
    Wait-For "chuyển xong" { (Status) -like "2 mục*" }
    Press @($Ctrl, 90)
    Wait-For "Ctrl+Z trả file đã chuyển" { Test-Path (Join-Path $folder "alpha3.txt") }
    Save-Shot "sau-khi-bam.png"
    Close

    # Ngoài thư mục thử thì không sửa được.
    $outside = Join-Path $root "ngoai"
    New-Item $outside -ItemType Directory -Force | Out-Null
    "x" | Set-Content (Join-Path $outside "cam.txt")
    Open $outside
    Wait-For "mở thư mục ngoài vùng thử" { (Status) -like "1 mục*" }
    Find "cam"
    Press @($Delete)
    Start-Sleep -Seconds 1
    Save-Shot "bi-chan.png"
    if (-not (Test-Path (Join-Path $outside "cam.txt"))) { throw "Chế độ thử không chặn" }
    "ĐẠT | chế độ thử chặn xóa ở ngoài" | Out-Host
    # Hộp báo lỗi đang ở trên cùng: bấm thẳng vào nó, không đưa cửa sổ chính lên.
    foreach ($up in 0, 2) { [Win]::keybd_event($Escape, 0, $up, [IntPtr]::Zero) }
    Start-Sleep -Milliseconds 300
    Close

    # Bản 1.0 tắt chế độ thử: xóa được ở thư mục thường, vẫn lấy lại được.
    $settings = Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt"
    if ((Get-Content $settings -Raw) -notlike "*che-do-thu=co*") { throw "Mở bản mới mà chế độ thử tự tắt" }
    Remove-Item $settings
    $sub = Join-Path $outside "Con"
    New-Item $sub -ItemType Directory | Out-Null
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $outside "zz.lnk"))
    $link.TargetPath = $other
    $link.Save()
    Open $outside
    Wait-For "mở thư mục khi không có file cài đặt" { (Status) -like "3 mục*" }
    Find "cam"
    Press @($Delete)
    Wait-For "xóa được khi chế độ thử tắt sẵn" { -not (Test-Path (Join-Path $outside "cam.txt")) }
    Press @($Ctrl, 90)
    Wait-For "Ctrl+Z lấy lại" { Test-Path (Join-Path $outside "cam.txt") }
    Wait-For "danh sách có lại 3 mục" { (Status) -like "3 mục*" }

    # Dãy thư mục trên thanh địa chỉ.
    function Title { $script:app.Refresh(); $script:app.MainWindowTitle }
    function Click([IntPtr]$Control, [int]$X, [int]$Y) {
        $at = [IntPtr](($Y -shl 16) -bor $X)
        [Win]::PostMessageW($Control, 0x201, [IntPtr]1, $at) | Out-Null
        [Win]::PostMessageW($Control, 0x202, [IntPtr]0, $at) | Out-Null
    }
    Find "zz"
    Press @($Enter)
    Wait-For "lối tắt tới thư mục mở ngay trong app" { (Title) -like "Kho*" }
    Save-Shot "thanh-dia-chi.png"
    $main = $script:app.MainWindowHandle
    $bar = [Win]::FindWindowEx($main, [IntPtr]::Zero, "ToolbarWindow32", $null)
    $box = [Win]::FindWindowEx($main, [IntPtr]::Zero, "Edit", $null)
    $size = New-Object Win+Rect
    [Win]::GetWindowRect($bar, [ref]$size) | Out-Null
    if ([Win]::IsWindowVisible($box)) { throw "Ô gõ hiện khi chưa bấm" }
    Click $bar 12 10
    Wait-For "bấm một nút trên thanh địa chỉ thì sang thư mục đó" { (Title) -notlike "Kho*" }
    Press @(18, 37)
    Wait-For "Alt+trái quay lại" { (Title) -like "Kho*" }
    Press @($Ctrl, 76)
    Wait-For "Ctrl+L hiện ô gõ" { [Win]::IsWindowVisible($box) }
    Press @($Escape)
    Wait-For "Esc trả lại dãy thư mục" { [Win]::IsWindowVisible($bar) -and -not [Win]::IsWindowVisible($box) }
    Press @(18, 38)
    Wait-For "Alt+lên về thư mục cha" { (Title) -like "thu -*" }
    Click $bar ($size.Right - $size.Left - 6) 10
    Wait-For "bấm chỗ trống thì gõ được đường dẫn" { [Win]::IsWindowVisible($box) }
    Save-Shot "o-go-dia-chi.png"
    Press @($Escape)
    Close

    # Tìm trong mọi thư mục con, rồi sửa từ kết quả tìm.
    $tree = Join-Path $root "cay"
    $deep = Join-Path $tree "mot\hai\ba"
    $near = Join-Path $tree "gan"
    New-Item $deep, $near -ItemType Directory | Out-Null
    "sau" | Set-Content (Join-Path $deep "phieu7.txt")
    "gan" | Set-Content (Join-Path $near "phieu7.txt")
    "tam" | Set-Content (Join-Path $deep "phieu8.txt")
    "x" | Set-Content (Join-Path $deep "khac.txt")
    Open $tree
    Wait-For "mở cây thư mục" { (Status) -like "2 mục*" }
    Press @($Ctrl, 70)
    Send-Text "phieu"
    Wait-For "gõ vào ô tìm thì ra file ở cấp 2 và cấp 4" { (Status) -like "3 mục*" }
    Start-Sleep -Milliseconds 700
    Save-Shot "tim-thu-muc-con.png"
    Press @($Enter)
    Find "phieu8"
    Press @($Delete)
    Wait-For "xóa một kết quả nằm sâu" { -not (Test-Path (Join-Path $deep "phieu8.txt")) }
    Wait-For "kết quả tìm bớt đi file đã xóa" { (Status) -like "2 mục*" }
    if ((Get-ChildItem $tree -Recurse -File).Count -ne 3) { throw "Xóa nhầm file" }
    Press @($Ctrl, 90)
    Wait-For "Ctrl+Z lấy lại đúng chỗ cũ" { Test-Path (Join-Path $deep "phieu8.txt") }
    Wait-For "kết quả tìm có lại 3 mục" { (Status) -like "3 mục*" }
    Find "phieu8"
    Press @($F2)
    Send-Text "phieu9"
    Press @($Enter)
    Wait-For "F2 đổi tên ngay trong thư mục con" { Test-Path (Join-Path $deep "phieu9.txt") }
    if ((Get-Content (Join-Path $deep "phieu9.txt")) -ne "tam") { throw "Đổi tên nhầm file" }
    if ((Get-Content (Join-Path $near "phieu7.txt")) -ne "gan") { throw "Đụng vào file trùng tên" }
    if ((Get-Content (Join-Path $deep "phieu7.txt")) -ne "sau") { throw "Đụng vào file trùng tên" }
    Start-Sleep -Milliseconds 1500
    Press @($Escape)
    Wait-For "Esc trả lại danh sách thường" { (Status) -like "2 mục*" }

    # Cỡ icon: icon to hơn thì mỗi trang chứa ít dòng hơn.
    $list = [Win]::FindWindowEx($script:app.MainWindowHandle, [IntPtr]::Zero, "SysListView32", $null)
    function Rows { [int][Win]::SendMessage($list, 0x1028, [IntPtr]::Zero, $null) }
    $small = Rows
    Press @($Ctrl, 0xBB)
    $medium = Rows
    Press @($Ctrl, 0xBB)
    $large = Rows
    Save-Shot "icon-lon.png"
    "ĐO | số dòng mỗi trang: nhỏ $small, vừa $medium, lớn $large" | Out-Host
    if (-not ($small -gt $medium -and $medium -gt $large)) { throw "Cỡ icon không đổi" }
    Close
    if ((Get-Content $settings -Raw) -notlike "*co-icon=lon*") { throw "Không nhớ cỡ icon" }
    Open $tree
    Wait-For "mở lại với icon lớn" { (Status) -like "2 mục*" }
    $list = [Win]::FindWindowEx($script:app.MainWindowHandle, [IntPtr]::Zero, "SysListView32", $null)
    if ((Rows) -ne $large) { throw "Mở lại thì cỡ icon khác" }
    Press @($Ctrl, 0xBD)
    Press @($Ctrl, 0xBD)
    if ((Rows) -ne $small) { throw "Không về được icon nhỏ" }
    "ĐẠT | đổi và nhớ cỡ icon" | Out-Host
    Close

    # Menu chuột phải có mục của Windows và phần mềm khác, chạy ở tiến trình riêng.
    $right = Join-Path $root "chuot-phai"
    New-Item $right -ItemType Directory | Out-Null
    "mot" | Set-Content (Join-Path $right "aa1.txt")
    "hai" | Set-Content (Join-Path $right "bb2.txt")
    function Tap([byte[]]$Keys) {
        foreach ($key in $Keys) {
            [Win]::keybd_event($key, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 20
            [Win]::keybd_event($key, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 40
        }
    }
    function Popup-Window {
        $found = [Win]::FindWindow("#32768", $null)
        if ($found -ne [IntPtr]::Zero -and [Win]::IsWindowVisible($found)) { $found } else { [IntPtr]::Zero }
    }
    # Trả về các mục; vạch ngăn là chuỗi rỗng.
    function Right-Click([string]$What) {
        Press @(0x5D)
        Wait-For "menu chuột phải: $What" { (Popup-Window) -ne [IntPtr]::Zero }
        Start-Sleep -Milliseconds 300
        $script:menu = [Win]::SendMessage((Popup-Window), 0x1E1, [IntPtr]::Zero, $null)
        $script:items = [Win]::Items($script:menu)
        "ĐO | $($What): $($script:items -join ' | ')" | Out-Host
    }
    function Pick([string]$Name) {
        $at = [array]::FindIndex($script:items, [Predicate[string]] { param($text) $text -like $Name })
        if ($at -lt 0) { throw "Menu không có $Name" }
        Move-To $script:menu $at
    }
    # Bấm mũi tên xuống tới khi đúng mục đó sáng lên.
    function Move-To([IntPtr]$Menu, [int]$At) {
        foreach ($step in 1..60) {
            if ([Win]::GetMenuState($Menu, $At, 0x400) -band 0x80) { return }
            Tap @(40)
        }
        throw "Không tới được mục thứ $At của menu"
    }
    function Only-Main { @(Get-Process qcfile).Count -eq 1 }
    Open $right
    Wait-For "mở thư mục thử menu" { (Status) -like "2 mục*" }
    Find "aa1"
    Right-Click "một file"
    Save-Shot "menu-chuot-phai.png"
    foreach ($name in "Send to*>", "Create shortcut*", "Xóa vào Thùng rác*", "Đổi tên*", "Thuộc tính*") {
        if (-not ($items -like $name)) { throw "Menu thiếu $name" }
    }
    if (@($items -like "Open with*").Count + @($items -like "Mở bằng*").Count -ne 1) { throw "Phải có đúng một mục mở bằng app khác" }
    foreach ($name in "Delete", "Rename", "Cut", "Copy", "Properties", "Open") {
        if ($items -contains $name) { throw "Còn mục $name của Windows, sẽ không qua phần chống mất file" }
    }
    Tap @($Escape)
    Wait-For "Esc đóng menu, tiến trình riêng tự thoát" { Only-Main }
    if ([Win]::GetForegroundWindow() -ne $script:app.MainWindowHandle) { throw "Đóng menu mà cửa sổ chính không nhận bàn phím" }

    Right-Click "tạo lối tắt"
    Pick "Create shortcut*"
    Tap @($Enter)
    Wait-For "mục của Windows chạy được" { @(Get-ChildItem $right -Filter *.lnk).Count -eq 1 }
    Wait-For "danh sách hiện lối tắt" { (Status) -like "3 mục*" }
    Wait-For "tiến trình riêng tự thoát sau khi xong" { Only-Main }

    Find "bb2"
    Right-Click "xóa"
    Pick "Xóa vào Thùng rác*"
    Tap @($Enter)
    Wait-For "Xóa trong menu đi qua QCfile" { -not (Test-Path (Join-Path $right "bb2.txt")) }
    if (-not (Test-Path (Join-Path $right "aa1.txt"))) { throw "Xóa nhầm file" }
    Wait-For "danh sách bớt một mục" { (Status) -like "2 mục*" }
    Press @($Ctrl, 90)
    Wait-For "Ctrl+Z lấy lại file xóa từ menu" { Test-Path (Join-Path $right "bb2.txt") }
    Wait-For "danh sách đủ 3 mục" { (Status) -like "3 mục*" }

    Press @($Ctrl, 65)
    Right-Click "nhiều file"
    Tap @($Escape)
    Wait-For "đóng menu nhiều file" { Only-Main }
    Close

    $empty = Join-Path $right "Trong"
    New-Item $empty -ItemType Directory | Out-Null
    Open $empty
    Wait-For "mở thư mục trống" { (Status) -like "0 mục*" }
    Right-Click "chỗ trống"
    Pick "New >"
    Tap @(39)
    Start-Sleep -Milliseconds 500
    $at = [array]::IndexOf($items, "New >")
    $sub = [Win]::GetSubMenu($menu, $at)
    $items = [Win]::Items($sub)
    "ĐO | menu New: $($items -join ' | ')" | Out-Host
    $at = [array]::IndexOf($items, "Text Document")
    if ($at -lt 0) { throw "Menu New không có Text Document" }
    Move-To $sub $at
    Tap @($Enter)
    Wait-For "New tạo file mới" { @(Get-ChildItem $empty -Filter *.txt).Count -eq 1 }
    foreach ($time in 1..5) {
        Start-Sleep -Seconds 2
        foreach ($other in Get-Process qcfile | Where-Object Id -ne $script:app.Id) {
            $waits = ($other.Threads | ForEach-Object { "$($_.Id):$($_.ThreadState)/$($_.WaitReason)" }) -join " "
            "ĐO | tiến trình menu $($other.Id): $waits$([Win]::WindowsOf($other.Id))" | Out-Host
        }
    }
    Wait-For "tiến trình menu New tự thoát" { Only-Main } 50
    Close

    # Mở lên đã phóng to thì các phần bên trong phải phủ hết cửa sổ, và lần sau vẫn phóng to.
    (Get-Content $settings -Raw) -replace "phong-to=\w+", "phong-to=co" | Set-Content $settings -NoNewline -Encoding utf8
    foreach ($time in 1, 2) {
        Open $tree
        Wait-For "mở ở trạng thái phóng to, lần $time" { (Status) -like "2 mục*" }
        $main = $script:app.MainWindowHandle
        $list = [Win]::FindWindowEx($main, [IntPtr]::Zero, "SysListView32", $null)
        $whole = New-Object Win+Rect; $area = New-Object Win+Rect; $inner = New-Object Win+Rect
        [Win]::GetWindowRect($main, [ref]$whole) | Out-Null
        [Win]::GetClientRect($main, [ref]$area) | Out-Null
        [Win]::GetWindowRect($list, [ref]$inner) | Out-Null
        Save-Shot "phong-to.png"
        $right = $whole.Right - $inner.Right
        $bottom = $whole.Bottom - $inner.Bottom
        "ĐO | cửa sổ $($area.Right)x$($area.Bottom), danh sách cách mép phải $right, mép dưới $bottom" | Out-Host
        if ($area.Right -lt 1010) { throw "Cửa sổ chưa phóng to" }
        if ($right -gt 20 -or $bottom -gt 60) { throw "Danh sách không phủ hết cửa sổ phóng to" }
        Close
    }
    (Get-Content $settings -Raw) -replace "phong-to=\w+", "phong-to=khong" | Set-Content $settings -NoNewline -Encoding utf8

    # Mục Explorer ẩn thì app cũng không hiện, kể cả khi bật hiện file ẩn; file ẩn thường thì hiện.
    $hidden = Join-Path $root "an"
    New-Item $hidden -ItemType Directory | Out-Null
    foreach ($name in "thuong.txt", "an-cua-toi.txt", "he-thong.sys") { "x" | Set-Content (Join-Path $hidden $name) }
    (Get-Item (Join-Path $hidden "an-cua-toi.txt")).Attributes = "Hidden"
    (Get-Item (Join-Path $hidden "he-thong.sys")).Attributes = "Hidden, System"
    Open $hidden
    Wait-For "lúc đầu chỉ hiện file thường" { (Status) -like "1 mục*" }
    Press @($Ctrl, 72)
    Wait-For "Ctrl+H hiện thêm file ẩn của người dùng, không hiện file hệ thống" { (Status) -like "2 mục*" }
    Close
    $all = Get-ChildItem C:\ -Force
    $protected = $all | Where-Object { $_.Attributes -band 2 -and $_.Attributes -band 4 }
    "ĐO | ổ C: có $($all.Count) mục, không hiện: $($protected.Name -join ', ')" | Out-Host
    if (-not $protected) { throw "Ổ C: phải có mục hệ thống" }
    Open "C:\"
    Wait-For "ổ C: hiện đúng các mục Explorer hiện" { (Status) -like "$($all.Count - $protected.Count) mục*" }

    # Sáng, tối. Đo độ sáng từng phần của cửa sổ: nền là màu gặp nhiều nhất, chữ là màu xa nền nhất.
    $personal = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
    function Set-Light([int]$Value) {
        New-Item $personal -Force | Out-Null
        Set-ItemProperty $personal AppsUseLightTheme $Value -Type DWord
        [Win]::SendMessage($script:app.MainWindowHandle, 0x1A, [IntPtr]::Zero, "ImmersiveColorSet") | Out-Null
        Start-Sleep -Milliseconds 600
    }
    function Measure-Area([Drawing.Bitmap]$Image, [int]$Left, [int]$Top, [int]$Right, [int]$Bottom) {
        $counts = @{}
        for ($y = $Top + 3; $y -lt [Math]::Min($Bottom - 3, $Top + 60); $y++) {
            for ($x = $Left + 3; $x -lt [Math]::Min($Right - 3, $Left + 160); $x++) {
                $level = [int]($Image.GetPixel($x, $y).GetBrightness() * 255)
                $counts[$level] = 1 + $counts[$level]
            }
        }
        $back = ($counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1).Key
        $far = ($counts.Keys | Sort-Object { [Math]::Abs($_ - $back) } -Descending | Select-Object -First 1)
        return $back, $far
    }
    function Test-Colors([bool]$Dark, [string]$Name) {
        Save-Shot "$Name.png"
        $image = New-Object Drawing.Bitmap (Join-Path (Resolve-Path $Out) "$Name.png")
        $main = $script:app.MainWindowHandle
        $frame = New-Object Win+Rect
        [Win]::GetWindowRect($main, [ref]$frame) | Out-Null
        $list = [Win]::FindWindowEx($main, [IntPtr]::Zero, "SysListView32", $null)
        $edit = [Win]::FindWindowEx($main, [IntPtr]::Zero, "Edit", $null)
        $parts = [ordered]@{
            "tab" = [Win]::FindWindowEx($main, [IntPtr]::Zero, "SysTabControl32", $null)
            "nút lùi" = [Win]::FindWindowEx($main, [IntPtr]::Zero, "Button", "◀")
            "nút Menu" = [Win]::FindWindowEx($main, [IntPtr]::Zero, "Button", "Menu ▾")
            "thanh địa chỉ" = [Win]::FindWindowEx($main, [IntPtr]::Zero, "ToolbarWindow32", $null)
            "ô lọc" = [Win]::FindWindowEx($main, $edit, "Edit", $null)
            "cột trái" = [Win]::FindWindowEx($main, [IntPtr]::Zero, "SysTreeView32", $null)
            "đầu cột" = [Win]::FindWindowEx($list, [IntPtr]::Zero, "SysHeader32", $null)
            "danh sách" = $list
            "dòng trạng thái" = [Win]::FindWindowEx($main, [IntPtr]::Zero, "msctls_statusbar32", $null)
        }
        $bad = @()
        foreach ($part in $parts.GetEnumerator()) {
            $area = New-Object Win+Rect
            [Win]::GetWindowRect($part.Value, [ref]$area) | Out-Null
            $back, $far = Measure-Area $image ($area.Left - $frame.Left) ($area.Top - $frame.Top) ($area.Right - $frame.Left) ($area.Bottom - $frame.Top)
            "ĐO | $Name, $($part.Key): nền $back, chữ $far" | Out-Host
            if ($part.Key -eq "ô lọc") {
                $edge = 0..3 | ForEach-Object { [int]($image.GetPixel($area.Left - $frame.Left + $_, $area.Top - $frame.Top + 10).GetBrightness() * 255) }
                "ĐO | $Name, viền ô lọc: $edge" | Out-Host
                # Ô đang gõ có viền trắng mảnh 1 điểm ảnh, như ô gõ tối của Windows.
                if ($Dark -and ($edge[1] -gt 110 -or ($Name -notlike "*mat-con-tro" -and $edge[0] -gt 190))) { $bad += "viền ô lọc" }
            }
            # Nút lùi đang mờ vì chưa đi đâu.
            $least = if ($part.Key -eq "nút lùi") { 30 } else { 60 }
            if (($back -lt 110) -ne $Dark -or [Math]::Abs($far - $back) -lt $least) { $bad += $part.Key }
        }
        $image.Dispose()
        if ($bad) { throw "Màu sai khi $($Name): $($bad -join ', ')" }
        "ĐẠT | màu $Name" | Out-Host
    }
    Test-Colors $false "sang"
    Set-Light 0
    Test-Colors $true "toi"
    # Dòng đang chọn cũng phải tối, cả khi con trỏ gõ ở nơi khác.
    Press @($Ctrl, 65)
    Test-Colors $true "toi-chon-het"
    Press @($Ctrl, 70)
    Test-Colors $true "toi-chon-het-mat-con-tro"
    Press @($Escape)
    Close
    Open "C:\"
    Wait-For "mở lại khi Windows đang tối" { (Status) -like "* mục*" }
    Start-Sleep -Milliseconds 500
    Test-Colors $true "toi-mo-lai"
    # Menu mở thì app chờ, nên bấm bằng tin gửi đi, không chờ trả lời.
    $button = [Win]::FindWindowEx($script:app.MainWindowHandle, [IntPtr]::Zero, "Button", "Menu ▾")
    Click $button 10 10
    Start-Sleep -Milliseconds 700
    $menu = [Win]::FindWindow("#32768", $null)
    $area = New-Object Win+Rect
    [Win]::GetWindowRect($menu, [ref]$area) | Out-Null
    $image = New-Object Drawing.Bitmap ([Math]::Max(1, $area.Right - $area.Left)), ([Math]::Max(1, $area.Bottom - $area.Top))
    $graphics = [Drawing.Graphics]::FromImage($image)
    $graphics.CopyFromScreen($area.Left, $area.Top, 0, 0, $image.Size)
    $image.Save((Join-Path (Resolve-Path $Out) "toi-menu.png"))
    $back, $far = Measure-Area $image 0 0 $image.Width $image.Height
    "ĐO | toi, menu $($image.Width)x$($image.Height): nền $back, chữ $far" | Out-Host
    if ($back -ge 110) { throw "Menu vẫn sáng" }
    foreach ($up in 0, 2) { [Win]::keybd_event($Escape, 0, $up, [IntPtr]::Zero) }
    Start-Sleep -Milliseconds 300
    Set-Light 1
    Test-Colors $false "sang-tro-lai"
    Close

    # Đo tốc độ.
    $many = Join-Path $root "nhieu"
    [IO.Directory]::CreateDirectory($many) | Out-Null
    foreach ($i in 1..20000) { [IO.File]::WriteAllText("$many\Hóa đơn số $i.txt", "") }
    foreach ($pair in @(@("ít file", $folder, "* mục*"), @("20.000 file", $many, "20.000 mục*"))) {
        $times = foreach ($run in 1..3) {
            Open $pair[1]
            $shown = $script:clock.ElapsedMilliseconds
            while ((Status) -notlike $pair[2]) { Start-Sleep -Milliseconds 5; if ($script:clock.Elapsed.TotalSeconds -gt 20) { throw "Không hiện đủ $($pair[0])" } }
            $ready = $script:clock.ElapsedMilliseconds
            Start-Sleep -Seconds 1
            $script:app.Refresh()
            $before = $script:app.TotalProcessorTime.TotalMilliseconds
            Start-Sleep -Seconds 2
            $script:app.Refresh()
            $idle = $script:app.TotalProcessorTime.TotalMilliseconds - $before
            $memory = $script:app.PrivateMemorySize64 / 1MB
            if ($run -eq 3 -and $pair[0] -ne "ít file") { Save-Shot "nhieu-file.png" }
            Close
            "ĐO | $($pair[0]), lần ${run}: cửa sổ $shown ms, đủ danh sách $ready ms, RAM riêng $('{0:N1}' -f $memory) MB, CPU khi đứng yên $idle ms trong 2 giây"
        }
        $times | Out-Host
        $times | ForEach-Object { "- $_" } | Out-File $env:GITHUB_STEP_SUMMARY -Append
    }
    "ĐO | exe {0:N0} KB" -f ((Get-Item $exePath).Length / 1KB) | Out-Host
} finally {
    if ($script:app -and -not $script:app.HasExited) { $script:app.Kill() }
}
