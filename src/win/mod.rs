//! Bọc mỏng các hàm Windows dùng ở nhiều nơi. Không hàm nào ở đây sửa ổ đĩa.

pub mod holders;
pub mod volume;

use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{FILETIME, SYSTEMTIME, WIN32_ERROR},
        System::{
            Com::{CoTaskMemFree, IBindCtx},
            SystemInformation::GetLocalTime,
            Time::{
                FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
                TzSpecificLocalTimeToSystemTime,
            },
        },
        UI::Shell::{
            IShellItem, KF_FLAG_DONT_VERIFY, SHCreateItemFromParsingName, SHGetKnownFolderPath,
            SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH,
        },
    },
    core::{GUID, HRESULT, HSTRING, PWSTR, Result},
};

use crate::model::view::{DAY, Days};

/// Dạng `\\?\` để đọc được đường dẫn dài và tên kết thúc bằng dấu chấm.
pub fn verbatim(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_owned();
    };
    if text.starts_with(r"\\?\") {
        path.to_owned()
    } else if let Some(share) = text.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{share}"))
    } else {
        PathBuf::from(format!(r"\\?\{text}"))
    }
}

/// Bỏ `\\?\`: `IFileOperation` không nhận dạng đó.
pub fn plain(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_owned();
    };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{share}"))
    } else {
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text))
    }
}

pub fn from_wide(text: &[u16]) -> OsString {
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    OsString::from_wide(&text[..end])
}

/// Lấy chuỗi Windows cấp rồi trả lại vùng nhớ.
pub fn take(text: PWSTR) -> OsString {
    if text.is_null() {
        return OsString::new();
    }
    // SAFETY: `text` là chuỗi kết thúc bằng 0 do Windows cấp bằng CoTaskMemAlloc, trả lại đúng một lần.
    unsafe {
        let copy = OsString::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` là hằng số tĩnh; chuỗi trả về được giải phóng trong `take`.
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.ok()?;
    Some(PathBuf::from(take(path))).filter(|path| !path.as_os_str().is_empty())
}

pub fn shell_item(path: &Path) -> Result<IShellItem> {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh; COM đã bật trên luồng gọi.
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>) }
}

pub fn item_path(item: &IShellItem) -> PathBuf {
    // SAFETY: `item` còn sống; chuỗi trả về được giải phóng trong `take`.
    let name = unsafe {
        item.GetDisplayName(SIGDN_FILESYSPATH)
            .or_else(|_| item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING))
    };
    name.map_or(PathBuf::new(), |name| PathBuf::from(take(name)))
}

/// Giờ trên máy của một mốc FILETIME.
pub fn local_time(time: u64) -> Option<SYSTEMTIME> {
    let time = FILETIME {
        dwLowDateTime: time as u32,
        dwHighDateTime: (time >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: mọi con trỏ là biến cục bộ.
    unsafe {
        FileTimeToSystemTime(&time, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(local)
}

/// `24/12/2026 15:04`.
pub fn date(time: u64) -> String {
    local_time(time)
        .filter(|_| time != 0)
        .map_or(String::new(), |t| {
            format!(
                "{:02}/{:02}/{} {:02}:{:02}",
                t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute
            )
        })
}

pub fn now() -> SYSTEMTIME {
    // SAFETY: hàm không có điều kiện gì.
    unsafe { GetLocalTime() }
}

/// Mốc FILETIME của một giờ trên máy.
fn from_local(local: &SYSTEMTIME) -> Option<u64> {
    let (mut utc, mut time) = (SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: mọi con trỏ là biến cục bộ.
    unsafe {
        TzSpecificLocalTimeToSystemTime(None, local, &mut utc).ok()?;
        SystemTimeToFileTime(&utc, &mut time).ok()?;
    }
    Some(u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime))
}

/// Các mốc ngày tính theo giờ trên máy, để nói "hôm nay", "tuần trước".
pub fn days() -> Days {
    let now = now();
    let start = |year: u16, month: u16, day: u16| {
        from_local(&SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDay: day,
            ..Default::default()
        })
        .unwrap_or(0)
    };
    let today = start(now.wYear, now.wMonth, now.wDay);
    // Ngày đổi giờ mùa hè dài ngắn khác nhau: lùi thêm nửa ngày rồi lấy đầu ngày đó.
    let before = |count: u64| match count {
        0 => today,
        _ => local_time(today.saturating_sub(count * DAY - DAY / 2))
            .map_or(0, |day| start(day.wYear, day.wMonth, day.wDay)),
    };
    let since_monday = u64::from((now.wDayOfWeek + 6) % 7);
    let (last_year, last_month) = match now.wMonth {
        1 => (now.wYear - 1, 12),
        month => (now.wYear, month - 1),
    };
    Days {
        today,
        yesterday: before(1),
        week: before(since_monday),
        last_week: before(since_monday + 7),
        month: start(now.wYear, now.wMonth, 1),
        last_month: start(last_year, last_month, 1),
        year: start(now.wYear, 1, 1),
        last_year: start(now.wYear - 1, 1, 1),
    }
}

/// Lời giải thích tiếng Việt cho các lỗi hay gặp; còn lại dùng lời của Windows.
pub fn explain(code: HRESULT) -> String {
    let text = match code.0 as u32 {
        0x8007_0005 | 0x8027_0021 | 0x8027_0022 => "Windows không cho phép (thiếu quyền)",
        0x8007_0002 | 0x8007_0003 => "không còn ở chỗ cũ",
        0x8007_0020 | 0x8007_0021 | 0x8027_0027 | 0x8027_0028 => "đang được app khác mở",
        0x8007_0070 | 0x8027_0032 | 0x8027_0033 | 0x8027_000E => "ổ đích hết chỗ",
        0x8007_00B7 | 0x8007_0050 => "tên đã có ở đích",
        0x8007_0013 => "ổ đĩa đang khóa chống ghi",
        0x8027_000D => "file quá lớn với kiểu định dạng của ổ đích",
        0x8027_0002 => "cần quyền quản trị",
        0x8027_0000 | 0x8027_0001 | 0x8000_4004 | 0x8007_04C7 => "đã dừng",
        0x8007_0570 | 0x8007_0017 => "file hoặc ổ đĩa bị hỏng",
        0x8007_0015 | 0x8007_01B1 | 0x8007_048F => "ổ đĩa đã bị rút ra hoặc chưa sẵn sàng",
        0x8007_045D | 0x8007_001D | 0x8007_001E | 0x8007_001F | 0x8007_0079 => {
            "ổ đĩa không trả lời đúng, hãy kiểm tra dây cắm hoặc sức khỏe ổ"
        }
        0x8007_0035 | 0x8007_0033 | 0x8007_0040 | 0x8007_0043 | 0x8007_04CF => {
            "không nối được tới máy hoặc ổ mạng"
        }
        0x8007_052E => "sai tên hoặc mật khẩu của ổ mạng",
        0x8007_007B | 0x8007_010B => "tên hoặc đường dẫn không hợp lệ",
        0x8007_00CE => "đường dẫn quá dài",
        0x8007_0091 => "thư mục không trống",
        0x8007_04C8 => "đang được app khác dùng",
        _ => {
            let message = code.message();
            let message = message.trim().trim_end_matches('.');
            return if message.is_empty() {
                format!("Windows báo lỗi {:#010x}", code.0)
            } else {
                format!("Windows báo “{message}” ({:#010x})", code.0)
            };
        }
    };
    text.to_owned()
}

pub fn explain_io(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => explain(WIN32_ERROR(code as u32).to_hresult()),
        None if error.to_string().contains("checksum") => {
            "nội dung bị hỏng (sai mã kiểm tra)".into()
        }
        None => error.to_string(),
    }
}
