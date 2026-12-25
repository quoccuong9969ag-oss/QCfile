//! Thông tin ổ đĩa: chỗ trống, kiểu định dạng, danh sách ổ.

use std::path::{Path, PathBuf};

use windows::{
    Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
        GetVolumePathNameW,
    },
    core::HSTRING,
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

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: PathBuf,
    pub label: String,
    pub free: Option<u64>,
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
            let free = free_space(&root);
            Drive { root, label, free }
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
