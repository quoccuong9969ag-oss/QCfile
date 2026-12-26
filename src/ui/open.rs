//! Mở file bằng app khác, hộp "Mở bằng", hộp Thuộc tính. Chạy ở luồng riêng: các lệnh này có thể chậm.

use std::{
    path::{Path, PathBuf},
    thread,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, TRUE},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile, STGM_READ,
        },
        System::Threading::GetCurrentThreadId,
        UI::{
            Shell::{
                IShellLinkW, OAIF_EXEC, OPENASINFO, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC,
                SHELLEXECUTEINFOW, SHOpenWithDialog, ShellExecuteExW, ShellLink,
            },
            WindowsAndMessaging::{
                DispatchMessageW, EnumThreadWindows, GetMessageW, IsWindowVisible, KillTimer, MSG,
                SW_SHOWNORMAL, SetTimer, TranslateMessage, WM_TIMER,
            },
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR},
};

use super::{Event, worker::Mailbox};
use crate::win::from_wide;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum How {
    Default,
    With,
    Properties,
}

pub fn open(mail: Mailbox, path: PathBuf, how: How) {
    let _ = thread::Builder::new()
        .name("mo-file".into())
        .spawn(move || {
            // SAFETY: bật COM cho luồng này, tắt lại trước khi luồng kết thúc.
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            match folder_behind(&path).filter(|_| how == How::Default) {
                Some(folder) => mail.send(Event::Folder(folder)),
                None => run(mail.window(), &path, how),
            }
            if com {
                // SAFETY: đi cặp với lần bật thành công.
                unsafe { CoUninitialize() };
            }
        });
}

/// Lối tắt `.lnk` dẫn tới thư mục còn mở được thì trả về thư mục đó. Chỉ đọc đường dẫn ghi trong
/// lối tắt, không nhờ Windows đi tìm đích đã mất.
fn folder_behind(path: &Path) -> Option<PathBuf> {
    if !path.extension()?.eq_ignore_ascii_case("lnk") {
        return None;
    }
    let mut buffer = [0u16; 1024];
    // SAFETY: COM đã bật trên luồng này; chuỗi và bộ đệm sống tới hết lời gọi.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
            .ok()?;
        link.GetPath(&mut buffer, std::ptr::null_mut(), 0).ok()?;
    }
    let folder = PathBuf::from(from_wide(&buffer));
    (folder.is_absolute() && folder.is_dir()).then_some(folder)
}

fn run(owner: HWND, path: &Path, how: How) {
    let file = HSTRING::from(path.as_os_str());
    let folder = HSTRING::from(path.parent().unwrap_or(path).as_os_str());
    let verb = HSTRING::from(match how {
        How::Properties => "properties",
        _ => "",
    });
    if how == How::With {
        let info = OPENASINFO {
            pcszFile: PCWSTR(file.as_ptr()),
            pcszClass: PCWSTR::null(),
            oaifInFlags: OAIF_EXEC,
        };
        // SAFETY: chuỗi trong `info` sống tới hết lời gọi.
        let _ = unsafe { SHOpenWithDialog(Some(owner), &info) };
        return;
    }
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC
            | if how == How::Properties {
                SEE_MASK_INVOKEIDLIST
            } else {
                0
            },
        hwnd: owner,
        lpVerb: if verb.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(verb.as_ptr())
        },
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: các chuỗi trong `info` sống tới hết lời gọi. Lỗi thì Windows tự báo.
    let shown = unsafe { ShellExecuteExW(&mut info) }.is_ok();
    if shown && how == How::Properties {
        wait_for_windows(this_thread, || 4);
    }
}

extern "system" fn count_visible(window: HWND, total: LPARAM) -> BOOL {
    // SAFETY: `total` trỏ tới biến cục bộ của `wait_for_windows`, còn sống trong lúc đếm.
    unsafe {
        if IsWindowVisible(window).as_bool() {
            *(total.0 as *mut u32) += 1;
        }
    }
    TRUE
}

/// Hộp Thuộc tính sống trên luồng đã mở nó: giữ luồng tới khi các hộp đã đóng được một lúc.
/// `patience` là số nửa giây phải chờ sau khi không còn hộp nào; `threads` là các luồng cần xem.
pub fn wait_for_windows(threads: impl Fn() -> Vec<u32>, patience: impl Fn() -> u32) {
    let mut message = MSG::default();
    let mut idle = 0;
    // SAFETY: vòng nhận tin thường; đồng hồ được tắt khi xong.
    unsafe {
        let timer = SetTimer(None, 0, 500, None);
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            if message.message == WM_TIMER && message.hwnd.is_invalid() {
                let mut windows = 0u32;
                for thread in threads() {
                    let total = LPARAM(&raw mut windows as isize);
                    let _ = EnumThreadWindows(thread, Some(count_visible), total);
                }
                idle = if windows == 0 { idle + 1 } else { 0 };
                if idle >= patience() {
                    break;
                }
            }
        }
        let _ = KillTimer(None, timer);
    }
}

pub fn this_thread() -> Vec<u32> {
    // SAFETY: hàm không có điều kiện gì.
    vec![unsafe { GetCurrentThreadId() }]
}
