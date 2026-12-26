//! Lấy chữ bên trong file, để tìm theo nội dung và để xem trước. Chỉ đọc.

use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
};

use windows::{
    Win32::Storage::IndexServer::{
        CHUNK_NO_BREAK, CHUNK_TEXT, IFILTER_INIT_CANON_HYPHENS, IFILTER_INIT_CANON_PARAGRAPHS,
        IFILTER_INIT_CANON_SPACES, IFILTER_INIT_HARD_LINE_BREAKS, IFilter, LoadIFilter, STAT_CHUNK,
    },
    core::{HSTRING, IUnknown, Interface, PWSTR},
};
use zip::ZipArchive;

use crate::{
    model::{
        decode,
        entry::Entry,
        text::{fold, matches},
        view::Type,
    },
    win::verbatim,
};

/// File chữ lớn hơn mức này thì không tìm bên trong.
const LARGEST: u64 = 64 << 20;
/// Đọc chừng này để biết có phải file chữ không.
const HEAD: usize = 8192;

/// Các loại Windows có sẵn bộ lấy chữ (PDF, Word và Excel đời cũ).
const FILTERED: &[&str] = &[
    "pdf", "doc", "dot", "xls", "xlt", "ppt", "pps", "rtf", "msg", "eml",
];
const WORD: &[&str] = &["docx", "docm", "dotx"];
const EXCEL: &[&str] = &["xlsx", "xlsm", "xltx"];
const SLIDES: &[&str] = &["pptx", "pptm", "ppsx"];
const OPEN: &[&str] = &["odt", "ods", "odp"];
const NEVER: &[&str] = &[
    "exe", "dll", "sys", "msi", "lnk", "db", "bin", "dat", "ttf", "otf",
];

/// Loại tài liệu mà chữ nằm lẫn trong định dạng riêng.
pub fn is_document(extension: &str) -> bool {
    [FILTERED, WORD, EXCEL, SLIDES, OPEN]
        .iter()
        .any(|kinds| kinds.contains(&extension))
}

/// File không thể có chữ để tìm: ảnh, video, nhạc, file nén, chương trình.
fn is_hopeless(entry: &Entry) -> bool {
    [Type::Picture, Type::Video, Type::Music, Type::Archive]
        .iter()
        .any(|kind| kind.fits(entry))
        || NEVER.contains(&&*entry.extension())
}

/// Nội dung có đủ các từ trong `query` (đã bỏ dấu) không. `None` là không đọc được.
/// Không đụng tới file còn trên đám mây, vì mở ra là Windows tải về.
pub fn contains(path: &Path, entry: &Entry, query: &str) -> Option<bool> {
    if entry.is_dir() || entry.is_cloud() || entry.size == 0 || is_hopeless(entry) {
        return Some(false);
    }
    match text(path, &entry.extension(), LARGEST) {
        Ok(text) => Some(text.is_some_and(|text| matches(&fold(&text), query))),
        Err(Unread) => None,
    }
}

/// Không đọc được: thiếu quyền, đang bị khóa, hỏng, có mật khẩu, hoặc quá lớn.
#[derive(Debug)]
pub struct Unread;

/// Chữ trong file. `Ok(None)` là file không có chữ. Luồng gọi phải bật COM.
/// File chữ dài hơn `limit` thì báo không đọc được.
pub fn text(path: &Path, extension: &str, limit: u64) -> Result<Option<String>, Unread> {
    if FILTERED.contains(&extension) {
        return filtered(path).map(Some).ok_or(Unread);
    }
    let mut file = File::open(verbatim(path)).map_err(|_| Unread)?;
    if [WORD, EXCEL, SLIDES, OPEN]
        .iter()
        .any(|kinds| kinds.contains(&extension))
    {
        return packed(file, extension).map(Some).ok_or(Unread);
    }
    let mut head = Vec::new();
    let mut start = Read::by_ref(&mut file).take(HEAD as u64);
    start.read_to_end(&mut head).map_err(|_| Unread)?;
    if head.len() < HEAD || decode::text(&head, false).is_none() {
        return Ok(decode::text(&head, true));
    }
    if file.metadata().map_err(|_| Unread)?.len() > limit {
        return Err(Unread);
    }
    let mut rest = Read::by_ref(&mut file).take(limit);
    rest.read_to_end(&mut head).map_err(|_| Unread)?;
    Ok(decode::text(&head, true))
}

/// Phần đầu của một file chữ, dài tối đa `limit` byte, và có đủ cả file không.
pub fn beginning(path: &Path, limit: u64) -> Option<(String, bool)> {
    let mut file = File::open(verbatim(path)).ok()?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(limit)
        .read_to_end(&mut bytes)
        .ok()?;
    let is_whole = (bytes.len() as u64) < limit || file.metadata().ok()?.len() <= limit;
    Some((decode::text(&bytes, is_whole)?, is_whole))
}

/// Word, Excel, PowerPoint đời mới và OpenDocument: file ZIP chứa XML.
fn packed(file: impl Read + Seek, extension: &str) -> Option<String> {
    let mut archive = ZipArchive::new(file).ok()?;
    let is_wanted = |name: &str| {
        let is_xml = name.ends_with(".xml");
        match extension {
            _ if WORD.contains(&extension) => {
                is_xml
                    && ["document", "header", "footer", "footnotes", "comments"]
                        .iter()
                        .any(|part| name.starts_with(&format!("word/{part}")))
            }
            _ if EXCEL.contains(&extension) => {
                name == "xl/sharedStrings.xml"
                    || (is_xml && name.starts_with("xl/worksheets/sheet"))
            }
            _ if SLIDES.contains(&extension) => {
                is_xml
                    && (name.starts_with("ppt/slides/slide")
                        || name.starts_with("ppt/notesSlides/notes"))
            }
            _ => name == "content.xml",
        }
    };
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .filter(|name| is_wanted(name))
        .collect();
    let mut out = String::new();
    for name in names {
        let mut xml = Vec::new();
        // File nén có thể bung ra rất lớn.
        let part = archive.by_name(&name).ok()?;
        part.take(LARGEST).read_to_end(&mut xml).ok()?;
        let xml = String::from_utf8_lossy(&xml);
        if name.starts_with("xl/worksheets/") {
            out += &decode::without_tags(&own_values(&xml));
        } else {
            out += &decode::without_tags(&xml);
        }
        out.push('\n');
    }
    Some(out)
}

/// Người viết ghi trong file Word, Excel, PowerPoint đời mới. Máy không có Office thì Windows không
/// đọc được thông tin này.
pub fn author(path: &Path, extension: &str) -> Option<String> {
    let is_office = [WORD, EXCEL, SLIDES].iter().any(|k| k.contains(&extension));
    let file = is_office.then(|| File::open(verbatim(path)).ok())??;
    let mut archive = ZipArchive::new(file).ok()?;
    let mut xml = Vec::new();
    let part = archive.by_name("docProps/core.xml").ok()?;
    part.take(1 << 20).read_to_end(&mut xml).ok()?;
    let xml = String::from_utf8_lossy(&xml);
    let (_, rest) = xml.split_once("<dc:creator>")?;
    let (name, _) = rest.split_once("</dc:creator>")?;
    Some(decode::without_tags(name).trim().to_owned())
}

/// Trong Excel, ô chữ chỉ ghi số thứ tự của chữ (`t="s"`): bỏ các ô đó để không tìm nhầm số.
fn own_values(sheet: &str) -> String {
    let mut cells = sheet.split("<c ");
    let mut out = cells.next().unwrap_or_default().to_owned();
    for cell in cells {
        let tag = &cell[..cell.find('>').unwrap_or(cell.len())];
        if tag.contains("t=\"s\"") {
            let rest = cell.find("</c>").map_or("", |end| &cell[end..]);
            out += rest;
        } else {
            out += "<c ";
            out += cell;
        }
    }
    out
}

/// Nhờ bộ lấy chữ của Windows, thứ mà ô tìm kiếm của Windows vẫn dùng.
fn filtered(path: &Path) -> Option<String> {
    const MOST: usize = LARGEST as usize;
    /// Vẫn còn chữ, nhưng đây là đoạn cuối (`FILTER_S_LAST_TEXT`).
    const LAST_TEXT: i32 = 0x0004_1709;
    /// Một phần nhúng không đọc được thì bỏ qua (`FILTER_E_EMBEDDING_UNAVAILABLE`, `..._LINK_...`).
    const SKIPPED: [u32; 2] = [0x8004_1707, 0x8004_1708];
    let flags = IFILTER_INIT_CANON_PARAGRAPHS.0
        | IFILTER_INIT_HARD_LINE_BREAKS.0
        | IFILTER_INIT_CANON_HYPHENS.0
        | IFILTER_INIT_CANON_SPACES.0;
    let mut out = String::new();
    // SAFETY: luồng này đã bật COM; con trỏ là biến cục bộ; `from_raw` nhận đúng một tham chiếu mà
    // `LoadIFilter` trao. Không xin thuộc tính nào, chỉ xin
    // phần chữ.
    unsafe {
        let mut raw = std::ptr::null_mut();
        LoadIFilter(
            &HSTRING::from(path.as_os_str()),
            None::<&IUnknown>,
            &mut raw,
        )
        .ok()?;
        if raw.is_null() {
            return None;
        }
        let filter = IUnknown::from_raw(raw).cast::<IFilter>().ok()?;
        let mut found = 0;
        if filter.Init(flags as u32, &[], &mut found) < 0 {
            return None;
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
    Some(out)
}
