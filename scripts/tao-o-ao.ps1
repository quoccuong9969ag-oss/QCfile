# Tạo hai ổ đĩa ảo để thử chuyển file sang ổ khác và hết chỗ. Chỉ dùng trên máy ảo của GitHub.
$ErrorActionPreference = "Stop"
if ($env:GITHUB_ACTIONS -ne "true") { throw "Chỉ chạy trên GitHub Actions" }

$disks = @(
    @{ Name = "QC_DISK_NTFS"; Letter = "Q"; Size = 512; Format = "fs=ntfs" },
    @{ Name = "QC_DISK_FAT32"; Letter = "R"; Size = 100; Format = "fs=fat32" }
)
foreach ($disk in $disks) {
    if (Test-Path "$($disk.Letter):\") { throw "Ổ $($disk.Letter): đã có sẵn" }
    $file = Join-Path $env:RUNNER_TEMP "$($disk.Name).vhdx"
    $script = Join-Path $env:RUNNER_TEMP "diskpart.txt"
    @"
create vdisk file="$file" maximum=$($disk.Size) type=expandable
select vdisk file="$file"
attach vdisk
create partition primary
format $($disk.Format) quick
assign letter=$($disk.Letter)
"@ | Out-File $script -Encoding ascii
    diskpart /s $script
    if ($LASTEXITCODE -ne 0) { throw "diskpart lỗi $LASTEXITCODE" }
    if (-not (Test-Path "$($disk.Letter):\")) { throw "Không thấy ổ $($disk.Letter):" }
    "$($disk.Name)=$($disk.Letter)" | Out-File $env:GITHUB_ENV -Append
}
