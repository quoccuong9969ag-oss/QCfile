//! Lấy chữ bên trong file, để tìm theo nội dung và để xem trước. Chỉ đọc.

use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
};

use zip::ZipArchive;

use super::filter;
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
    "pdf", "doc", "dot", "xls", "xlt", "ppt", "pps", "msg", "eml",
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
    extension == "rtf"
        || [FILTERED, WORD, EXCEL, SLIDES, OPEN]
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
        return filter::text(path, extension).map(Some).map_err(|_| Unread);
    }
    let mut file = File::open(verbatim(path)).map_err(|_| Unread)?;
    if [WORD, EXCEL, SLIDES, OPEN]
        .iter()
        .any(|kinds| kinds.contains(&extension))
    {
        return packed(file, extension).map(Some).ok_or(Unread);
    }
    if extension == "rtf" {
        let mut bytes = Vec::new();
        file.take(LARGEST)
            .read_to_end(&mut bytes)
            .map_err(|_| Unread)?;
        return Ok(Some(decode::rtf(&bytes)));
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
