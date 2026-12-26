//! Các mục đang nằm trong Thùng rác, hỏi qua File Explorer. Chỉ đọc.

use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Storage::EnhancedStorage::PKEY_Size,
        System::Com::IBindCtx,
        UI::Shell::{
            BHID_EnumItems, FOLDERID_RecycleBinFolder, IEnumShellItems, IShellItem, IShellItem2,
            KF_FLAG_DEFAULT, SHGetKnownFolderItem, SHQUERYRBINFO, SHQueryRecycleBinW,
            SIGDN_FILESYSPATH, SIGDN_PARENTRELATIVE,
        },
    },
    core::{GUID, Interface, PCWSTR, Result},
};

use crate::{
    model::entry::{DIRECTORY, Entry, More, extension},
    win::{take, verbatim},
};

const RECYCLE: GUID = GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871);
/// `System.Recycle.DeletedFrom` và `System.Recycle.DateDeleted`.
const DELETED_FROM: PROPERTYKEY = PROPERTYKEY {
    fmtid: RECYCLE,
    pid: 2,
};
const DATE_DELETED: PROPERTYKEY = PROPERTYKEY {
    fmtid: RECYCLE,
    pid: 3,
};

/// Một mục trong Thùng rác.
pub struct Binned {
    pub item: IShellItem,
    /// Chỗ thật trên ổ đĩa, dạng `C:\$Recycle.Bin\...\$RABCDEF.txt`.
    pub path: PathBuf,
    /// Tên và thư mục lúc chưa xóa.
    pub name: String,
    pub folder: PathBuf,
    pub deleted: u64,
    pub size: u64,
}

/// Gọi `each` cho từng mục. Luồng gọi phải bật COM.
pub fn each(mut each: impl FnMut(Binned)) -> Result<()> {
    // SAFETY: mọi đối tượng sống tới hết hàm; chuỗi Windows cấp được trả lại trong `take`.
    unsafe {
        let bin: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = bin.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        loop {
            let mut found = [None];
            let mut count = 0;
            items.Next(&mut found, Some(&mut count))?;
            let [Some(item)] = found else {
                return Ok(());
            };
            let Ok(more) = item.cast::<IShellItem2>() else {
                continue;
            };
            let Ok(path) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
                continue;
            };
            let path = PathBuf::from(take(path));
            let mut name = item.GetDisplayName(SIGDN_PARENTRELATIVE).map_or_else(
                |_| String::new(),
                |name| take(name).to_string_lossy().into_owned(),
            );
            // Explorer đang giấu đuôi file thì tên này không có đuôi; tên trên ổ đĩa luôn có.
            let ending = extension(path.as_os_str());
            if !ending.is_empty() && extension(name.as_ref()) != ending {
                name += &format!(".{ending}");
            }
            let deleted = more.GetFileTime(&DATE_DELETED).map_or(0, |time| {
                u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
            });
            each(Binned {
                path,
                name,
                folder: more
                    .GetString(&DELETED_FROM)
                    .map_or_else(|_| PathBuf::new(), |text| PathBuf::from(take(text))),
                deleted,
                size: more.GetUInt64(&PKEY_Size).unwrap_or(0),
                item,
            });
        }
    }
}

/// Các mục để hiện trong danh sách. Tên của mục là chỗ thật trên ổ đĩa.
pub fn read() -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    each(|binned| {
        let info = fs::symlink_metadata(verbatim(&binned.path));
        let (attributes, created) = info.map_or((0, 0), |info| {
            (info.file_attributes() & DIRECTORY, info.creation_time())
        });
        let entry = Entry::new(
            binned.path.into_os_string(),
            attributes,
            binned.size,
            created,
            binned.deleted,
        );
        entries.push(entry.titled(More {
            title: Some(binned.name),
            place: binned.folder.to_string_lossy().into_owned(),
            ..More::default()
        }));
    })?;
    Ok(entries)
}

/// Số mục và tổng cỡ trên mọi ổ.
pub fn measure() -> (u64, u64) {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` là biến cục bộ, cỡ đã điền; tên rỗng là mọi ổ.
    match unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) } {
        Ok(()) => (info.i64NumItems.max(0) as u64, info.i64Size.max(0) as u64),
        Err(_) => (0, 0),
    }
}

/// Mục nằm trong Thùng rác của ổ nào đó.
pub fn holds(path: &Path) -> bool {
    path.components().nth(2).is_some_and(|part| {
        part.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("$recycle.bin")
    })
}
