//! Nhờ bộ lấy chữ của Windows (IFilter), thứ mà ô tìm kiếm của Windows vẫn dùng. Chỉ đọc.

use std::{fs, path::Path};

use windows::{
    Win32::{
        Storage::IndexServer::{
            CHUNK_NO_BREAK, CHUNK_TEXT, IFILTER_INIT_CANON_HYPHENS, IFILTER_INIT_CANON_PARAGRAPHS,
            IFILTER_INIT_CANON_SPACES, IFILTER_INIT_HARD_LINE_BREAKS, IFilter, LoadIFilter,
            STAT_CHUNK,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CLSIDFromString, CoCreateInstance, IPersistFile,
                IPersistStream, IStream, STGM_READ,
            },
            Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::Shell::{PropertiesSystem::IInitializeWithStream, SHCreateMemStream},
    },
    core::{GUID, HSTRING, IUnknown, Interface, PCWSTR, PWSTR},
};

use crate::win::from_wide;

/// Đọc nhiều nhất chừng này chữ, và chỉ mở file nhỏ hơn mức này.
const MOST: usize = 64 << 20;

/// Giá trị mặc định của một khóa trong phần đăng ký loại file.
fn registered(key: &str) -> Option<String> {
    let mut text = [0u16; 128];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: mọi con trỏ là biến cục bộ, cỡ truyền đúng.
    let result = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(key),
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let text = from_wide(&text).to_string_lossy().into_owned();
    (result.is_ok() && !text.is_empty()).then_some(text)
}

/// Bộ lấy chữ đã đăng ký cho loại file này.
fn find(extension: &str) -> Option<GUID> {
    let handler = registered(&format!(".{extension}\\PersistentHandler"))?;
    let id = registered(&format!(
        "CLSID\\{handler}\\PersistentAddinsRegistered\\{{89BCB740-6119-101A-BCB7-00DD010655AF}}"
    ))?;
    // SAFETY: chuỗi sống tới hết câu lệnh.
    unsafe { CLSIDFromString(&HSTRING::from(id)) }.ok()
}

/// Mở file bằng bộ lấy chữ. Bộ của PDF chỉ nhận dòng dữ liệu, bộ của Office đời cũ chỉ nhận tên file.
fn open(path: &Path, extension: &str) -> Result<IFilter, String> {
    let told = |step: &str, error: windows::core::Error| format!("{step}: {:?}", error.code());
    let id = find(extension).ok_or("máy không có bộ lấy chữ cho loại file này")?;
    // SAFETY: luồng này đã bật COM; mọi đối tượng và chuỗi sống tới hết lời gọi.
    unsafe {
        let filter: IFilter = CoCreateInstance(&id, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
            .map_err(|error| told("tạo", error))?;
        let stream = || -> Result<IStream, String> {
            let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
            if size > MOST as u64 {
                return Err("quá lớn".into());
            }
            let bytes = fs::read(path).map_err(|error| error.to_string())?;
            SHCreateMemStream(Some(&bytes)).ok_or("thiếu bộ nhớ".into())
        };
        if let Ok(start) = filter.cast::<IInitializeWithStream>() {
            let opened = start.Initialize(&stream()?, STGM_READ.0);
            opened.map_err(|error| told("mở", error))?;
        } else if let Ok(start) = filter.cast::<IPersistStream>() {
            let opened = start.Load(&stream()?);
            opened.map_err(|error| told("mở", error))?;
        } else {
            let start = filter.cast::<IPersistFile>();
            start
                .and_then(|start| start.Load(&HSTRING::from(path.as_os_str()), STGM_READ))
                .map_err(|error| told("mở", error))?;
        }
        Ok(filter)
    }
}

/// Cách chung của Windows, cho các bộ lấy chữ không đăng ký theo đuôi file.
fn load(path: &Path) -> Result<IFilter, String> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: con trỏ là biến cục bộ; `from_raw` nhận đúng một tham chiếu mà `LoadIFilter` trao.
    unsafe {
        LoadIFilter(
            &HSTRING::from(path.as_os_str()),
            None::<&IUnknown>,
            &mut raw,
        )
        .map_err(|error| format!("LoadIFilter: {:?}", error.code()))?;
        if raw.is_null() {
            return Err("LoadIFilter không trả về gì".into());
        }
        let filter = IUnknown::from_raw(raw).cast::<IFilter>();
        filter.map_err(|error| error.to_string())
    }
}

/// Chữ trong file, hoặc lý do không lấy được. Luồng gọi phải bật COM.
pub fn text(path: &Path, extension: &str) -> Result<String, String> {
    /// Vẫn còn chữ, nhưng đây là đoạn cuối (`FILTER_S_LAST_TEXT`).
    const LAST_TEXT: i32 = 0x0004_1709;
    /// Một phần nhúng không đọc được thì bỏ qua (`FILTER_E_EMBEDDING_UNAVAILABLE`, `..._LINK_...`).
    const SKIPPED: [u32; 2] = [0x8004_1707, 0x8004_1708];
    let flags = IFILTER_INIT_CANON_PARAGRAPHS.0
        | IFILTER_INIT_HARD_LINE_BREAKS.0
        | IFILTER_INIT_CANON_HYPHENS.0
        | IFILTER_INIT_CANON_SPACES.0;
    let filter = open(path, extension)
        .or_else(|first| load(path).map_err(|second| format!("{first}; {second}")))?;
    let mut out = String::new();
    // SAFETY: con trỏ là biến cục bộ, cỡ truyền đúng. Không xin thuộc tính nào, chỉ xin phần chữ.
    unsafe {
        let mut found = 0;
        let code = filter.Init(flags as u32, &[], &mut found);
        if code < 0 {
            return Err(format!("bắt đầu: {code:#x}"));
        }
        let mut buffer = [0u16; 4096];
        while out.len() < MOST {
            let mut chunk = STAT_CHUNK::default();
            let code = filter.GetChunk(&mut chunk);
            if SKIPPED.contains(&(code as u32)) {
                continue;
            }
            if code < 0 {
                break; // Hết file.
            }
            if chunk.flags.0 & CHUNK_TEXT.0 == 0 {
                continue;
            }
            if chunk.breakType != CHUNK_NO_BREAK {
                out.push('\n');
            }
            loop {
                let mut length = buffer.len() as u32;
                let code = filter.GetText(&mut length, PWSTR(buffer.as_mut_ptr()));
                if code < 0 {
                    break;
                }
                let length = buffer.len().min(length as usize);
                out += &String::from_utf16_lossy(&buffer[..length]);
                if code == LAST_TEXT || length == 0 || out.len() > MOST {
                    break;
                }
            }
        }
    }
    Ok(out)
}
