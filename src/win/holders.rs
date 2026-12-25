//! App nào đang mở một file, hỏi qua Restart Manager. Chỉ hỏi, không tắt app nào.

use std::path::PathBuf;

use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS},
        System::RestartManager::{
            CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
            RmStartSession,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use super::from_wide;

struct Session(u32);

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: phiên do `RmStartSession` mở, đóng đúng một lần.
        let _ = unsafe { RmEndSession(self.0) };
    }
}

/// Tên các app, bỏ trùng. Không hỏi được thì trả về rỗng.
pub fn holders(files: &[PathBuf]) -> Vec<String> {
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    let mut handle = 0;
    // SAFETY: `key` đủ chỗ theo tài liệu (CCH_RM_SESSION_KEY + 1).
    if unsafe { RmStartSession(&mut handle, None, PWSTR(key.as_mut_ptr())) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let session = Session(handle);
    let names: Vec<HSTRING> = files.iter().map(|f| HSTRING::from(f.as_os_str())).collect();
    let pointers: Vec<PCWSTR> = names.iter().map(|name| PCWSTR(name.as_ptr())).collect();
    // SAFETY: các chuỗi trong `names` sống lâu hơn lời gọi.
    if unsafe { RmRegisterResources(session.0, Some(&pointers), None, None) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut found: Vec<RM_PROCESS_INFO> = Vec::new();
    for _ in 0..4 {
        let (mut needed, mut count, mut reason) = (0, found.len() as u32, 0);
        // SAFETY: `count` là đúng số phần tử của `found`.
        let result = unsafe {
            RmGetList(
                session.0,
                &mut needed,
                &mut count,
                Some(found.as_mut_ptr()),
                &mut reason,
            )
        };
        if result == ERROR_SUCCESS {
            found.truncate(count as usize);
            let mut apps: Vec<String> = found
                .iter()
                .map(|app| from_wide(&app.strAppName).to_string_lossy().into_owned())
                .collect();
            apps.sort();
            apps.dedup();
            return apps;
        }
        if result != ERROR_MORE_DATA {
            break;
        }
        found.resize(needed as usize + 2, RM_PROCESS_INFO::default());
    }
    Vec::new()
}
