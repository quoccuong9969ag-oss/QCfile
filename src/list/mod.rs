//! Đọc thư mục và theo dõi thay đổi. Chỉ đọc.

pub mod bin;
pub mod content;
pub mod details;
pub mod filter;
pub mod search;
pub mod tree;
pub mod watch;

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{ERROR_NO_MORE_FILES, FILETIME, HANDLE},
        Storage::FileSystem::{
            FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchNameMatch,
            FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
        },
    },
    core::{HSTRING, Result},
};

use crate::{
    model::entry::Entry,
    win::{from_wide, verbatim},
};

struct Search(HANDLE);

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: handle do FindFirstFileExW mở, đóng đúng một lần.
        let _ = unsafe { FindClose(self.0) };
    }
}

/// Mọi mục trong thư mục. Cỡ và ngày lấy ngay từ kết quả, không mở từng file.
pub fn read(folder: &Path) -> Result<Vec<Entry>> {
    let mut found = WIN32_FIND_DATAW::default();
    let pattern = verbatim(folder).join("*");
    // SAFETY: `found` có đúng kiểu mà `FindExInfoBasic` ghi vào.
    let search = Search(unsafe {
        FindFirstFileExW(
            &HSTRING::from(pattern.as_os_str()),
            FindExInfoBasic,
            (&raw mut found).cast(),
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    }?);
    let time = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    let mut entries = Vec::new();
    loop {
        let name = from_wide(&found.cFileName);
        if name != "." && name != ".." {
            entries.push(Entry::new(
                name,
                found.dwFileAttributes,
                u64::from(found.nFileSizeHigh) << 32 | u64::from(found.nFileSizeLow),
                time(found.ftCreationTime),
                time(found.ftLastWriteTime),
            ));
        }
        // SAFETY: `search` còn mở và `found` là biến cục bộ.
        if let Err(error) = unsafe { FindNextFileW(search.0, &mut found) } {
            return if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                Ok(entries)
            } else {
                Err(error)
            };
        }
    }
}
