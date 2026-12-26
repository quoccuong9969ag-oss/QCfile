//! Mở file bằng app khác, hộp "Mở bằng", hộp Thuộc tính. Chạy ở luồng riêng: các lệnh này có thể chậm.

use std::{
    path::{Path, PathBuf},
    thread,
};

use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{
            Shell::{
                OAIF_EXEC, OPENASINFO, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
                SHOpenWithDialog, ShellExecuteExW,
            },
            WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, KillTimer, MSG, SW_SHOWNORMAL, SetTimer, WM_TIMER,
            },
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::worker::Mailbox;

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
            run(mail.window(), &path, how);
            if com {
                // SAFETY: đi cặp với lần bật thành công.
                unsafe { CoUninitialize() };
            }
        });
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
        wait_for_properties();
    }
}

/// Hộp Thuộc tính sống trên luồng đã mở nó: giữ luồng tới khi hộp đóng.
fn wait_for_properties() {
    use windows::Win32::{
        Foundation::{LPARAM, TRUE},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{EnumThreadWindows, IsWindowVisible},
    };
    extern "system" fn count(window: HWND, total: LPARAM) -> windows::core::BOOL {
        // SAFETY: `total` trỏ tới biến cục bộ của lời gọi EnumThreadWindows bên dưới.
        unsafe {
            if IsWindowVisible(window).as_bool() {
                *(total.0 as *mut u32) += 1;
            }
        }
        TRUE
    }
    let mut message = MSG::default();
    let mut idle = 0;
    // SAFETY: vòng nhận tin thường; đồng hồ được tắt khi xong.
    unsafe {
        let timer = SetTimer(None, 0, 500, None);
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
            if message.message == WM_TIMER {
                let mut windows = 0u32;
                let _ = EnumThreadWindows(
                    GetCurrentThreadId(),
                    Some(count),
                    LPARAM(&raw mut windows as isize),
                );
                idle = if windows == 0 { idle + 1 } else { 0 };
                if idle >= 4 {
                    break;
                }
            }
        }
        let _ = KillTimer(None, timer);
    }
}
