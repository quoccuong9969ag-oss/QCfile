# App lạ để thử kéo thả: nửa trên là nút kéo file ra, nửa dưới nhận file thả vào. Chỉ dùng trên CI.
param([string]$Folder)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object Windows.Forms.Form -Property @{ Text = "AppNgoai"; StartPosition = "Manual"; Left = 660; Top = 0; Width = 340; Height = 300; TopMost = $true }
$from = New-Object Windows.Forms.Label -Property @{ Text = "KEO"; Dock = "Top"; Height = 120; BackColor = "LightBlue" }
$to = New-Object Windows.Forms.Label -Property @{ Text = "THA"; Dock = "Fill"; BackColor = "LightGreen"; AllowDrop = $true }
$form.Controls.Add($to); $form.Controls.Add($from)
$from.Add_MouseDown({
    # Như 7-Zip: file tạm, kéo xong là xóa ngay.
    $files = @(Get-ChildItem (Join-Path $Folder "tam") | ForEach-Object FullName)
    $data = New-Object Windows.Forms.DataObject ([Windows.Forms.DataFormats]::FileDrop), ([string[]]$files)
    $done = $from.DoDragDrop($data, [Windows.Forms.DragDropEffects]"Copy, Move")
    foreach ($file in $files) { Remove-Item $file -Force -ErrorAction SilentlyContinue }
    "$done" | Set-Content (Join-Path $Folder "ket-qua.txt")
})
$to.Add_DragEnter({ $_.Effect = "Copy" })
$to.Add_DragOver({ $_.Effect = "Copy" })
$to.Add_DragDrop({ $_.Data.GetData([Windows.Forms.DataFormats]::FileDrop) | Set-Content (Join-Path $Folder "nhan-duoc.txt") -Encoding utf8 })
[Windows.Forms.Application]::Run($form)
