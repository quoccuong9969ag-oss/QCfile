//! Thông tin ổ đĩa: chỗ trống, kiểu định dạng, danh sách ổ.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
            GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
        },
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    },
    core::{HSTRING, w},
};

use super::from_wide;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_REMOTE: u32 = 4;

fn wide(path: &Path) -> HSTRING {
    HSTRING::from(path.as_os_str())
}

/// Gốc của ổ chứa `path`: `C:\` hoặc thư mục nơi gắn ổ.
pub fn root(path: &Path) -> Option<PathBuf> {
    let mut buffer = vec![0; path.as_os_str().len().max(260) + 2];
    // SAFETY: vùng nhớ đủ chỗ, độ dài do slice mang theo.
    unsafe { GetVolumePathNameW(&wide(path), &mut buffer) }.ok()?;
    Some(PathBuf::from(from_wide(&buffer)))
}

pub fn same(a: &Path, b: &Path) -> bool {
    match (root(a), root(b)) {
        (Some(a), Some(b)) => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
        _ => false,
    }
}

pub fn free_space(path: &Path) -> Option<u64> {
    let mut free = 0;
    // SAFETY: `free` là biến cục bộ.
    unsafe { GetDiskFreeSpaceExW(&wide(path), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// FAT32 không chứa được file từ 4 GB.
pub fn largest_file(path: &Path) -> u64 {
    let mut name = [0; 32];
    let found = root(path).is_some_and(|root| {
        // SAFETY: vùng nhớ cục bộ, độ dài do slice mang theo.
        unsafe { GetVolumeInformationW(&wide(&root), None, None, None, None, Some(&mut name)) }
            .is_ok()
    });
    let name = from_wide(&name).to_string_lossy().into_owned();
    if found && name.starts_with("FAT") {
        u64::from(u32::MAX)
    } else {
        u64::MAX
    }
}

/// Cỡ của Thùng rác trên ổ chứa `path`. Mục lớn hơn cỡ này bị Windows xóa hẳn mà không báo trước
/// cho app (PLAN.md, B15), nên phải tự so.
pub fn bin_size(path: &Path) -> u64 {
    const GB: u64 = 1 << 30;
    let Some(root) = root(path) else {
        return 0;
    };
    let mut buffer = [0; 64];
    // SAFETY: vùng nhớ cục bộ, độ dài do slice mang theo.
    let named = unsafe { GetVolumeNameForVolumeMountPointW(&wide(&root), &mut buffer) };
    let name = from_wide(&buffer).to_string_lossy().into_owned();
    let id = name
        .find('{')
        .zip(name.find('}'))
        .map(|(from, to)| &name[from..=to]);
    if let Some(id) = id.filter(|_| named.is_ok()) {
        let key =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}");
        let mut megabytes = 0u32;
        let mut length = size_of::<u32>() as u32;
        // SAFETY: đọc một số DWORD vào biến cục bộ, cỡ truyền đúng.
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                w!("MaxCapacity"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut megabytes).cast()),
                Some(&mut length),
            )
        };
        if read.is_ok() {
            return u64::from(megabytes) << 20;
        }
    }
    // Chưa có cài đặt cho ổ này: đoán theo cỡ ổ, thà hỏi thừa còn hơn mất file.
    let mut total = 0;
    // SAFETY: `total` là biến cục bộ.
    if unsafe { GetDiskFreeSpaceExW(&wide(&root), None, Some(&mut total), None) }.is_err() {
        return 0;
    }
    total.min(40 * GB) / 20 + total.saturating_sub(40 * GB) / 25
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub root: PathBuf,
    pub label: String,
    pub free: Option<u64>,
    /// Cỡ của cả ổ; 0 là chưa đọc được.
    pub total: u64,
}

/// Có thể chậm với ổ mạng hay USB hỏng: không gọi trên luồng giao diện.
pub fn drives() -> Vec<Drive> {
    // SAFETY: hàm không có điều kiện gì.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|index| mask & (1 << index) != 0)
        .map(|index| {
            let root = PathBuf::from(format!("{}:\\", char::from(b'A' + index)));
            let mut name = [0; 64];
            // SAFETY: vùng nhớ cục bộ, độ dài do slice mang theo.
            let label = unsafe {
                GetVolumeInformationW(&wide(&root), Some(&mut name), None, None, None, None)
            }
            .map_or(String::new(), |()| {
                from_wide(&name).to_string_lossy().into_owned()
            });
            let (mut free, mut total) = (0, 0);
            // SAFETY: hai biến cục bộ.
            let read = unsafe {
                GetDiskFreeSpaceExW(&wide(&root), Some(&mut free), Some(&mut total), None)
            };
            Drive {
                root,
                label,
                free: read.is_ok().then_some(free),
                total,
            }
        })
        .collect()
}

/// Ổ tháo lắp hoặc ổ mạng: không giữ handle theo dõi, để rút ra được.
pub fn is_detachable(path: &Path) -> bool {
    root(path).is_none_or(|root| {
        // SAFETY: chuỗi sống tới hết câu lệnh.
        let kind = unsafe { GetDriveTypeW(&wide(&root)) };
        kind == DRIVE_REMOVABLE || kind == DRIVE_REMOTE
    })
}
