//! Biểu tượng file, lấy từ danh sách biểu tượng chung của Windows.
//! Biểu tượng chung theo đuôi file hiện ngay; biểu tượng riêng của exe, lnk do luồng khác thay sau.

use std::{
    path::PathBuf,
    sync::mpsc::{self, Sender},
    thread,
};

use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES,
        },
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        UI::{
            Controls::HIMAGELIST,
            Shell::{
                SHFILEINFOW, SHGFI_FLAGS, SHGFI_SMALLICON, SHGFI_SYSICONINDEX,
                SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetIconOverlayIndexW,
            },
        },
    },
    core::HSTRING,
};

use super::{Event, worker::Mailbox};

fn ask(name: &HSTRING, attributes: FILE_FLAGS_AND_ATTRIBUTES, extra: SHGFI_FLAGS) -> (usize, i32) {
    let mut info = SHFILEINFOW::default();
    // SAFETY: `info` là biến cục bộ, cỡ truyền đúng.
    let list = unsafe {
        SHGetFileInfoW(
            name,
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_SMALLICON | extra,
        )
    };
    (list, info.iIcon)
}

/// Danh sách biểu tượng nhỏ của Windows. Dùng chung, không được xóa.
pub fn system_list() -> HIMAGELIST {
    HIMAGELIST(ask(&"x".into(), FILE_ATTRIBUTE_NORMAL, SHGFI_USEFILEATTRIBUTES).0 as isize)
}

/// Biểu tượng theo đuôi file, không đụng tới ổ đĩa.
pub fn by_kind(extension: &str, is_dir: bool) -> i32 {
    let kind = if is_dir {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    ask(
        &format!("x.{extension}").into(),
        kind,
        SHGFI_USEFILEATTRIBUTES,
    )
    .1
}

pub fn has_own_icon(extension: &str) -> bool {
    ["exe", "lnk", "ico", "url", "scr"].contains(&extension)
}

/// Luồng tìm biểu tượng riêng của từng file.
pub fn start(mail: Mailbox) -> Sender<PathBuf> {
    let (sender, receiver) = mpsc::channel::<PathBuf>();
    let _ = thread::Builder::new()
        .name("bieu-tuong".into())
        .spawn(move || {
            // SAFETY: bật COM cho luồng này; luồng sống tới khi app thoát.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            while let Ok(path) = receiver.recv() {
                let name = HSTRING::from(path.as_os_str());
                let (found, icon) = ask(&name, FILE_FLAGS_AND_ATTRIBUTES(0), SHGFI_FLAGS(0));
                if found != 0 {
                    mail.send(Event::Icon(path, icon));
                }
            }
        });
    sender
}

/// Biểu tượng ổ đĩa, không đụng tới ổ.
pub fn drive(root: &str) -> i32 {
    ask(
        &root.into(),
        FILE_ATTRIBUTE_DIRECTORY,
        SHGFI_USEFILEATTRIBUTES,
    )
    .1
}

/// Số của dấu mũi tên "liên kết"; 0 là không có.
pub fn link_overlay() -> u32 {
    const IDO_SHGIOI_LINK: i32 = 0x0FFF_FFFE;
    // SAFETY: tên rỗng là hỏi số của một dấu có sẵn, theo tài liệu của hàm.
    let index = unsafe { SHGetIconOverlayIndexW(None, IDO_SHGIOI_LINK) };
    u32::try_from(index).unwrap_or(0)
}
