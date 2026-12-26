//! Báo khi thư mục đang xem thay đổi. Mỗi lần theo dõi là một luồng, dừng khi bỏ `Watch`.

use std::{
    fs::File,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    thread,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
            FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME,
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, ReadDirectoryChangesW,
        },
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Threading::{
                CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
            },
        },
    },
    core::Result,
};

use crate::win::verbatim;

/// Gom các thay đổi dồn dập thành một lần đọc lại.
const PAUSE_MS: u32 = 200;

pub struct Watch {
    stop: OwnedHandle,
    thread: Option<thread::JoinHandle<()>>,
    folder: HANDLE,
}

fn event() -> Result<OwnedHandle> {
    // SAFETY: handle mới được giao trọn cho OwnedHandle.
    unsafe {
        Ok(OwnedHandle::from_raw_handle(
            CreateEventW(None, true, false, None)?.0,
        ))
    }
}

fn raw(handle: &impl AsRawHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

impl Watch {
    /// `changed` được gọi trên luồng riêng, sau mỗi đợt thay đổi.
    pub fn start(folder: &Path, changed: impl Fn() + Send + 'static) -> Option<Self> {
        // Chia sẻ cả quyền xóa để app khác vẫn đổi tên và xóa được thư mục này.
        let folder = File::options()
            .access_mode(FILE_LIST_DIRECTORY.0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED).0)
            .open(verbatim(folder))
            .ok()?;
        let stop = event().ok()?;
        let handle = raw(&folder);
        let stop_copy = stop.try_clone().ok()?;
        let thread = thread::Builder::new()
            .name("theo-doi".into())
            .stack_size(128 << 10)
            .spawn(move || {
                let _ = run(&folder, &stop_copy, &changed);
            })
            .ok()?;
        Some(Self {
            stop,
            thread: Some(thread),
            folder: handle,
        })
    }

    /// Handle của thư mục, để hỏi Windows báo trước khi rút ổ.
    pub fn handle(&self) -> HANDLE {
        self.folder
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: `stop` còn mở.
        let _ = unsafe { SetEvent(raw(&self.stop)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join(); // Chờ để chắc chắn handle đã đóng trước khi rút ổ.
        }
    }
}

fn run(folder: &File, stop: &OwnedHandle, changed: &dyn Fn()) -> Result<()> {
    let ready = event()?;
    // `u32` để vùng nhớ thẳng hàng 4 byte như Windows yêu cầu.
    let mut buffer = vec![0u32; 4096];
    loop {
        let mut overlapped = OVERLAPPED {
            hEvent: raw(&ready),
            ..Default::default()
        };
        // SAFETY: `buffer` và `overlapped` sống tới khi lượt đọc xong hoặc bị hủy và chờ hủy xong ở dưới.
        unsafe {
            ReadDirectoryChangesW(
                raw(folder),
                buffer.as_mut_ptr().cast(),
                size_of_val(buffer.as_slice()) as u32,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                None,
                Some(&mut overlapped),
                None,
            )?;
            let woken = WaitForMultipleObjects(&[raw(stop), raw(&ready)], false, INFINITE);
            let mut length = 0;
            if woken == WAIT_OBJECT_0 {
                let _ = CancelIoEx(raw(folder), Some(&overlapped));
                let _ = GetOverlappedResult(raw(folder), &overlapped, &mut length, true);
                return Ok(());
            }
            // Không cần xem thay đổi gì: tràn bộ đệm (0 byte hoặc lỗi) cũng dẫn tới đọc lại cả thư mục.
            let result = GetOverlappedResult(raw(folder), &overlapped, &mut length, true);
            if WaitForSingleObject(raw(stop), PAUSE_MS) == WAIT_OBJECT_0 {
                return Ok(());
            }
            changed();
            if let Err(error) = result
                && error.code() != windows::Win32::Foundation::ERROR_NOTIFY_ENUM_DIR.to_hresult()
            {
                return Err(error); // Thư mục đã bị xóa hoặc ổ đã rút.
            }
        }
    }
}
