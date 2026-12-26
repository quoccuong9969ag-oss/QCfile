# Kéo thả bằng chuột thật rồi xem ổ đĩa có đúng không. Có chuyển file: chỉ chạy trên CI.
param([string]$Exe = "target\x86_64-pc-windows-msvc\release\qcfile.exe", [string]$Out = "shots")
$ErrorActionPreference = "Stop"
if ($env:QCFILE_MAY_AO -ne "1") { throw "Chỉ chạy trên máy ảo" }
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Kt {
    public struct Rect { public int Left, Top, Right, Bottom; }
    public struct Point { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, IntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref Point p);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr w, uint m, IntPtr a, StringBuilder text);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr Send(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint id);
    [DllImport("kernel32.dll")] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr at, IntPtr size, uint type, uint protect);
    [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr p, IntPtr at, IntPtr size, uint type);
    [DllImport("kernel32.dll")] static extern bool WriteProcessMemory(IntPtr p, IntPtr at, byte[] data, IntPtr size, out IntPtr done);
    [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr at, byte[] data, IntPtr size, out IntPtr done);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    // Hỏi khung của một dòng, tab, nút; 8 byte đầu của khung là tham số vào. Trả về điểm giữa trên màn hình.
    public static Point Middle(IntPtr w, uint message, int index, long input) {
        uint id; GetWindowThreadProcessId(w, out id);
        IntPtr p = OpenProcess(0x38, false, id), done;
        IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)64, 0x3000, 4);
        byte[] data = new byte[16]; BitConverter.GetBytes(input).CopyTo(data, 0);
        WriteProcessMemory(p, at, data, (IntPtr)16, out done);
        IntPtr ok = Send(w, message, (IntPtr)index, at);
        ReadProcessMemory(p, at, data, (IntPtr)16, out done);
        VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
        if (ok == IntPtr.Zero) throw new Exception("Không hỏi được khung " + index);
        int left = BitConverter.ToInt32(data, 0), top = BitConverter.ToInt32(data, 4);
        int right = BitConverter.ToInt32(data, 8), bottom = BitConverter.ToInt32(data, 12);
        Point point; point.X = left + Math.Min(40, (right - left) / 2); point.Y = (top + bottom) / 2;
        ClientToScreen(w, ref point); return point;
    }
    // Lời báo ở phần bên phải của dòng trạng thái.
    public static string Message(IntPtr w) {
        uint id; GetWindowThreadProcessId(w, out id);
        IntPtr p = OpenProcess(0x38, false, id), done;
        IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)2048, 0x3000, 4);
        byte[] data = new byte[2048];
        Send(w, 0x40D, (IntPtr)1, at);
        ReadProcessMemory(p, at, data, (IntPtr)2048, out done);
        VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
        return Encoding.Unicode.GetString(data).Split((char)0)[0];
    }
    public static string Text(IntPtr w) { var b = new StringBuilder(600); SendMessageW(w, 13, (IntPtr)600, b); return b.ToString(); }
}
"@
New-Item $Out -ItemType Directory -Force | Out-Null
$shots = (Resolve-Path $Out).Path
$exePath = (Resolve-Path $Exe).Path
$root = Join-Path $env:RUNNER_TEMP "keo-tha"
$env:QCFILE_DU_LIEU = Join-Path $root "du-lieu"
$folder = Join-Path $root "thu"; $second = Join-Path $root "tab-hai"; $pinned = Join-Path $root "da-ghim"
$store = Join-Path $folder "Kho"; $outside = Join-Path $root "ngoai"
New-Item $env:QCFILE_DU_LIEU, $store, $second, $pinned, (Join-Path $folder "Cha"), (Join-Path $outside "tam") -ItemType Directory -Force | Out-Null
"che-do-thu=khong`r`nghim=$pinned`r`ncua-so=0 0 650 600`r`ncot=200 100 60 60`r`ntab=$folder`r`ntab=$second`r`ntab-dang-xem=0`r`n" |
    Set-Content (Join-Path $env:QCFILE_DU_LIEU "cai-dat.txt") -NoNewline -Encoding utf8
foreach ($name in "a1", "a2", "a3", "a4", "a5") { "noi dung $name" | Set-Content (Join-Path $folder "$name.txt") }
"trong con" | Set-Content (Join-Path $folder "Cha\x.txt")

function Child([string]$Class) { [Kt]::FindWindowEx($script:main, [IntPtr]::Zero, $Class, $null) }
function Status { [Kt]::Text((Child "msctls_statusbar32")) + " / " + (Get-Process -Id $script:app.Id).MainWindowTitle }
function Shot([string]$Name) {
    $image = New-Object Drawing.Bitmap 1024, 700
    $graphics = [Drawing.Graphics]::FromImage($image)
    try { $graphics.CopyFromScreen(0, 0, 0, 0, $image.Size); $image.Save((Join-Path $shots $Name)) } catch { "Không chụp được: $_" | Out-Host }
}
function Wait-For([string]$What, [scriptblock]$Test, [int]$Seconds = 10) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $Test)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) {
            Shot "keo-loi.png"
            Get-ChildItem $root -Recurse -File | ForEach-Object { "   có: $($_.FullName)" } | Out-Host
            throw "Không thấy: $What. Trạng thái: $(Status) / $([Kt]::Message((Child "msctls_statusbar32")))"
        }
        Start-Sleep -Milliseconds 20
    }
    "ĐẠT | $What" | Out-Host
}
function Has([string]$Path, [string]$Text) { (Test-Path $Path) -and (Get-Content $Path -Raw).Trim() -eq $Text }
function Key([byte]$Code, [bool]$Down) { [Kt]::keybd_event($Code, 0, $(if ($Down) { 0 } else { 2 }), [IntPtr]::Zero); Start-Sleep -Milliseconds 40 }
function Undo { [Kt]::SetForegroundWindow($script:main) | Out-Null; Key 17 $true; Key 90 $true; Key 90 $false; Key 17 $false }
# Các mục theo đúng thứ tự trên màn hình: thư mục trước, rồi file.
function Row([string]$Name) {
    $names = @(Get-ChildItem $script:shown -Directory | Sort-Object Name) + @(Get-ChildItem $script:shown -File | Sort-Object Name) | ForEach-Object Name
    $at = [array]::IndexOf([string[]]$names, $Name)
    if ($at -lt 0) { throw "Không có dòng $Name" }
    Settle $names.Count
    [Kt]::Middle($script:list, 0x100E, $at, 2) # LVIR_LABEL
}
function Settle([int]$Count) { Wait-For "danh sách có $Count mục" { (Status) -like "$Count mục*" }; Start-Sleep -Milliseconds 250 }
function Blank { $area = New-Object Kt+Rect; [Kt]::GetClientRect($script:list, [ref]$area) | Out-Null; $at = New-Object Kt+Point; $at.X = 100; $at.Y = $area.Bottom - 60; [Kt]::ClientToScreen($script:list, [ref]$at) | Out-Null; $at }
function Tab([int]$Index) { [Kt]::Middle($script:tabs, 0x130A, $Index, 0) }
function Glide($From, $To) {
    foreach ($step in 1..12) {
        [Kt]::SetCursorPos($From.X + ($To.X - $From.X) * $step / 12, $From.Y + ($To.Y - $From.Y) * $step / 12) | Out-Null
        [Kt]::mouse_event(1, 0, 0, 0, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 15
    }
}
# Nhấn ở `From`, đi qua từng điểm, nhả ở điểm cuối. `Via` là nơi dừng lại 1,2 giây.
function Drag($From, $To, [byte[]]$Hold = @(), $Via = $null, [bool]$Right = $false, [string]$Picture = "", [bool]$Cancel = $false) {
    $down, $up = if ($Right) { 8, 16 } else { 2, 4 }
    [Kt]::SetCursorPos($From.X, $From.Y) | Out-Null; Start-Sleep -Milliseconds 60
    [Kt]::mouse_event($down, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    if ($Via) { Glide $From $Via; Start-Sleep -Milliseconds 1200; $From = $Via }
    Glide $From $To
    foreach ($code in $Hold) { Key $code $true }
    Start-Sleep -Milliseconds 300
    if ($Picture) { Shot $Picture }
    if ($Cancel) { Key 27 $true; Key 27 $false }
    [Kt]::mouse_event($up, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 100
    foreach ($code in $Hold) { Key $code $false }
}

try {
    $script:app = Start-Process $exePath -PassThru
    while ($script:app.MainWindowHandle -eq 0) { Start-Sleep -Milliseconds 20; $script:app.Refresh() }
    $script:main = $script:app.MainWindowHandle; $script:list = Child "SysListView32"; $script:tabs = Child "SysTabControl32"
    $script:shown = $folder
    [Kt]::SetForegroundWindow($script:main) | Out-Null
    Settle 7

    # Trong danh sách.
    $a1 = Join-Path $folder "a1.txt"; $a1In = Join-Path $store "a1.txt"
    Drag (Row "a1.txt") (Row "Kho") -Picture "keo-vao-thu-muc.png"
    Wait-For "kéo file vào thư mục thì chuyển" { (Has $a1In "noi dung a1") -and -not (Test-Path $a1) }
    Wait-For "báo rõ đã chuyển vào đâu" { [Kt]::Message((Child "msctls_statusbar32")) -eq "Đã chuyển 1 mục vào Kho. Ctrl+Z để hoàn tác." }
    Undo
    Wait-For "Ctrl+Z trả file về chỗ cũ" { (Has $a1 "noi dung a1") -and -not (Test-Path $a1In) }
    Drag (Row "a1.txt") (Row "Kho") -Hold 17
    Wait-For "giữ Ctrl thì chép" { (Has $a1In "noi dung a1") -and (Has $a1 "noi dung a1") }
    Undo
    Wait-For "Ctrl+Z bỏ bản chép" { -not (Test-Path $a1In) }
    Drag (Row "a2.txt") (Blank)
    Drag (Row "a2.txt") (Row "Kho") -Cancel $true
    Drag (Row "Cha") (Row "Cha")
    Start-Sleep -Milliseconds 800
    if (@(Get-ChildItem $folder -Recurse -File).Count -ne 6 -or @(Get-ChildItem $store).Count) { throw "Thả lại chỗ cũ, bấm Esc, hoặc thả vào chính nó mà file vẫn bị đụng" }
    "ĐẠT | thả lại chỗ cũ, Esc, thả vào chính nó: không đổi gì" | Out-Host
    Drag (Row "Cha") (Row "Kho")
    Wait-For "kéo cả thư mục" { (Has (Join-Path $store "Cha\x.txt") "trong con") -and -not (Test-Path (Join-Path $folder "Cha")) }

    # Nhiều file, sang tab khác.
    $from = Row "a2.txt"; $to = Row "a3.txt"
    [Kt]::SetCursorPos($from.X, $from.Y) | Out-Null; foreach ($flag in 2, 4) { [Kt]::mouse_event($flag, 0, 0, 0, [IntPtr]::Zero) }
    Key 16 $true; [Kt]::SetCursorPos($to.X, $to.Y) | Out-Null; foreach ($flag in 2, 4) { [Kt]::mouse_event($flag, 0, 0, 0, [IntPtr]::Zero) }; Key 16 $false
    Start-Sleep -Milliseconds 600
    Drag $to (Tab 1)
    Wait-For "kéo nhiều file lên tab khác" { (Has (Join-Path $second "a2.txt") "noi dung a2") -and (Has (Join-Path $second "a3.txt") "noi dung a3") }
    Drag (Row "a4.txt") (Blank) -Via (Tab 1) -Picture "keo-qua-tab.png"
    Wait-For "giữ trên tab thì tab mở ra, thả vào danh sách của nó" { (Has (Join-Path $second "a4.txt") "noi dung a4") -and (Status) -like "*tab-hai*" }
    $script:shown = $second

    # Cột trái, thanh địa chỉ, nút chuột phải.
    $tree = Child "SysTreeView32"
    $title = [Kt]::Send($tree, 0x110A, [IntPtr]0, [IntPtr]0)
    $item = [Kt]::Send($tree, 0x110A, [IntPtr]4, $title)
    Drag (Row "a2.txt") ([Kt]::Middle($tree, 0x1104, 1, [long]$item)) -Picture "keo-vao-cot-trai.png"
    Wait-For "kéo vào thư mục đã ghim" { Has (Join-Path $pinned "a2.txt") "noi dung a2" }
    $bar = Child "ToolbarWindow32"
    $last = [int][Kt]::Send($bar, 0x418, [IntPtr]0, [IntPtr]0) - 2
    Drag (Row "a3.txt") ([Kt]::Middle($bar, 0x41D, $last, 0))
    Wait-For "kéo lên thanh địa chỉ" { Has (Join-Path $root "a3.txt") "noi dung a3" }
    Drag (Row "a4.txt") (Blank) -Right $true
    Wait-For "kéo bằng nút phải thì hiện menu" { $menu = [Kt]::FindWindow("#32768", $null); $menu -ne [IntPtr]::Zero -and [Kt]::IsWindowVisible($menu) }
    Shot "keo-nut-phai.png"
    Key 40 $true; Key 40 $false; Key 13 $true; Key 13 $false
    Wait-For "chép ngay trong thư mục đó" { (Has (Join-Path $second "a4 (2).txt") "noi dung a4") -and (Has (Join-Path $second "a4.txt") "noi dung a4") }

    # App khác. File tạm bị xóa ngay khi thả xong, nên bản nhận được phải đủ từ trước.
    $big = Join-Path $outside "tam\lon.bin"
    $bytes = New-Object byte[] (60MB); (New-Object Random 5).NextBytes($bytes); [IO.File]::WriteAllBytes($big, $bytes)
    $hash = (Get-FileHash $big).Hash
    $result = Join-Path $outside "ket-qua.txt"
    $other = Start-Process pwsh -ArgumentList "-NoProfile", "-STA", "-File", (Join-Path $PSScriptRoot "app-ngoai.ps1"), $outside -PassThru -NoNewWindow
    Wait-For "mở app lạ" { [Kt]::FindWindow([NullString]::Value, "AppNgoai") -ne [IntPtr]::Zero } 30
    Start-Sleep -Milliseconds 500
    $source = New-Object Kt+Point -Property @{ X = 800; Y = 80 }; $sink = New-Object Kt+Point -Property @{ X = 800; Y = 220 }
    Drag $source (Blank) -Hold 17
    Wait-For "app lạ kéo xong" { Test-Path $result } 40
    if ((Get-FileHash (Join-Path $second "lon.bin")).Hash -ne $hash) { throw "File nhận từ app lạ bị thiếu" }
    if (Test-Path $big) { throw "App lạ phải tự xóa file tạm" }
    "ĐẠT | nhận đủ file từ app xóa file tạm ngay sau khi thả ($(Get-Content $result))" | Out-Host
    Remove-Item $result
    "doi cho" | Set-Content (Join-Path $outside "tam\doi.txt")
    Drag $source (Blank) -Hold 16
    Wait-For "app lạ kéo xong, giữ Shift" { Test-Path $result } 20
    if (-not (Has (Join-Path $second "doi.txt") "doi cho")) { throw "Chuyển từ app lạ mà không có file" }
    if ((Get-Content $result) -ne "None") { throw "Phải trả lời None để app lạ không tự xóa bản gốc, đang là $(Get-Content $result)" }
    "ĐẠT | chuyển từ app lạ" | Out-Host
    Drag (Row "a4.txt") $sink
    $list2 = Join-Path $outside "nhan-duoc.txt"
    Wait-For "kéo từ QCfile sang app lạ" { (Test-Path $list2) -and (Get-Content $list2) -eq (Join-Path $second "a4.txt") }
    if (-not (Has (Join-Path $second "a4.txt") "noi dung a4")) { throw "Kéo sang app lạ làm mất bản gốc" }
    Stop-Process $other

    # File Explorer thật, cả hai chiều.
    $window = Join-Path $root "cua-so-explorer"
    New-Item $window -ItemType Directory | Out-Null
    # Explorer chỉ cho kéo khi nhấn trúng icon hoặc chữ, nên tên phải đủ dài.
    "tu explorer" | Set-Content (Join-Path $window "e1-ten-du-dai-de-nhan-chuot-vao.txt")
    Start-Process explorer.exe $window
    Wait-For "mở File Explorer" { $script:explorer = [Kt]::FindWindow("CabinetWClass", [NullString]::Value); $script:explorer -ne [IntPtr]::Zero } 40
    Start-Sleep -Seconds 2
    [Kt]::SetWindowPos($script:explorer, [IntPtr]::Zero, 640, 0, 384, 600, 0x40) | Out-Null
    Start-Sleep -Seconds 1
    $condition = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ControlTypeProperty), ([Windows.Automation.ControlType]::ListItem)
    $found = $null
    Wait-For "thấy file trong Explorer" { $script:found = [Windows.Automation.AutomationElement]::FromHandle($script:explorer).FindFirst("Descendants", $condition); $script:found } 20
    $area = $script:found.Current.BoundingRectangle
    "ĐO | Explorer: mục $($script:found.Current.Name) ở $area" | Out-Host
    $file = New-Object Kt+Point -Property @{ X = [int]($area.Left + 40); Y = [int]($area.Top + $area.Height / 2) }
    $free = New-Object Kt+Point -Property @{ X = [int]($area.Left + 40); Y = 480 }
    Drag (Row "a4.txt") $free -Picture "keo-sang-explorer.png"
    Wait-For "kéo từ QCfile sang Explorer" { (Has (Join-Path $window "a4.txt") "noi dung a4") -and -not (Test-Path (Join-Path $second "a4.txt")) }
    Start-Sleep -Seconds 1
    $script:found = [Windows.Automation.AutomationElement]::FromHandle($script:explorer).FindAll("Descendants", $condition) | Where-Object { $_.Current.Name -like "e1*" } | Select-Object -First 1
    $area = $script:found.Current.BoundingRectangle
    $file = New-Object Kt+Point -Property @{ X = [int]($area.Left + 40); Y = [int]($area.Top + $area.Height / 2) }
    [Kt]::SetForegroundWindow($script:explorer) | Out-Null
    Drag $file (Blank) -Picture "keo-tu-explorer.png"
    Wait-For "kéo từ Explorer vào QCfile" { (Has (Join-Path $second "e1-ten-du-dai-de-nhan-chuot-vao.txt") "tu explorer") -and -not (Test-Path (Join-Path $window "e1-ten-du-dai-de-nhan-chuot-vao.txt")) }
    Undo
    Wait-For "Ctrl+Z trả file về Explorer" { Has (Join-Path $window "e1-ten-du-dai-de-nhan-chuot-vao.txt") "tu explorer" }

    # Thùng rác là dòng cuối của cột trái.
    $bin = [IntPtr]::Zero
    $next = [Kt]::Send($tree, 0x110A, [IntPtr]0, [IntPtr]0)
    while ($next -ne [IntPtr]::Zero) { $bin = $next; $next = [Kt]::Send($tree, 0x110A, [IntPtr]1, $bin) }
    [Kt]::Send($tree, 0x1114, [IntPtr]0, $bin) | Out-Null
    [Kt]::SetForegroundWindow($script:main) | Out-Null
    $thrown = Join-Path $second "a4 (2).txt"
    Drag (Row "a4 (2).txt") ([Kt]::Middle($tree, 0x1104, 1, [long]$bin)) -Picture "keo-vao-thung-rac.png"
    Wait-For "kéo vào Thùng rác ở cột trái" { -not (Test-Path $thrown) }
    Undo
    Wait-For "Ctrl+Z lấy lại từ Thùng rác" { Has $thrown "noi dung a4" }

    $script:app.CloseMainWindow() | Out-Null
    if (-not $script:app.WaitForExit(8000)) { throw "Đóng cửa sổ mà app không thoát" }
    if ($script:app.ExitCode -ne 0) { throw "Mã thoát $($script:app.ExitCode)" }
} finally {
    foreach ($up in 4, 16) { [Kt]::mouse_event($up, 0, 0, 0, [IntPtr]::Zero) }
    if ($script:app -and -not $script:app.HasExited) { $script:app.Kill() }
    if ($other -and -not $other.HasExited) { $other.Kill() }
}
