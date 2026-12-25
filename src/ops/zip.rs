//! Nén và giải nén ZIP (PLAN.md, B7). Chỉ xóa thứ chính thao tác này vừa tạo.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, FileTimes},
    io::{self, BufReader, BufWriter, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{
    Ask, Report,
    engine::{DONE, Engine, exists, measure, name_of, refused},
    gate,
    own::Journal,
    shell::move_over_nothing,
    transfer::random,
    undo::Step,
};
use crate::{
    list::tree::walk,
    model::{entry::extension, format, names},
    win::{explain, explain_io, local_time, verbatim, volume},
};

/// Loại đã nén sẵn: nén nữa chỉ tốn thời gian.
const PACKED: [&str; 18] = [
    "7z", "aac", "avi", "docx", "gz", "heic", "jpeg", "jpg", "mkv", "mov", "mp3", "mp4", "png",
    "pptx", "rar", "webp", "xlsx", "zip",
];
const OFFLINE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

/// File hoặc thư mục tạm, tự xóa nếu thao tác không xong.
struct Temporary {
    path: PathBuf,
    is_dir: bool,
    keep: bool,
}

impl Temporary {
    fn file(folder: &Path) -> Result<(Self, File), String> {
        let path = folder.join(format!("qcfile-{:016x}.tam", random()));
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(verbatim(&path))
            .map_err(|e| explain_io(&e))?;
        Ok((
            Self {
                path,
                is_dir: false,
                keep: false,
            },
            file,
        ))
    }
    fn folder(folder: &Path) -> Result<Self, String> {
        let path = folder.join(format!("qcfile-{:016x}.tam", random()));
        // `create_dir` báo lỗi nếu đã có, nên thư mục này chắc chắn do app tạo.
        fs::create_dir(verbatim(&path)).map_err(|e| explain_io(&e))?;
        Ok(Self {
            path,
            is_dir: true,
            keep: false,
        })
    }
    /// Đổi sang tên thật còn trống.
    fn settle(mut self, folder: &Path, name: &str) -> Result<PathBuf, String> {
        let name = names::free(name, self.is_dir, |name| exists(&folder.join(name)));
        let path = folder.join(name);
        move_over_nothing(&self.path, &path).map_err(|e| explain(e.code()))?;
        self.keep = true;
        Ok(path)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        let path = verbatim(&self.path);
        let _ = if self.is_dir {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
    }
}

/// Cộng dồn số byte đã làm và hỏi có dừng không, khoảng mỗi 4 MB một lần.
struct Meter<'a, A: Ask> {
    ask: &'a mut A,
    text: &'a str,
    done: u64,
    told: u64,
    total: u64,
}

impl<A: Ask> Meter<'_, A> {
    fn add(&mut self, bytes: u64) -> Result<(), String> {
        self.done += bytes;
        if self.done - self.told >= 4 << 20 {
            self.told = self.done;
            if !self
                .ask
                .progress(self.text, self.done.min(self.total), self.total)
            {
                return Err("đã dừng theo yêu cầu".into());
            }
        }
        Ok(())
    }
}

/// Chép hết `from` sang `to`, dừng nếu vượt `limit`. Trả về số byte.
fn pump<A: Ask>(
    from: &mut impl Read,
    to: &mut impl Write,
    limit: u64,
    meter: &mut Meter<A>,
) -> Result<u64, String> {
    let mut buffer = vec![0; 256 << 10];
    let mut done = 0;
    loop {
        let length = match from.read(&mut buffer) {
            Ok(0) => return Ok(done),
            Ok(length) => length,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(explain_io(&error)),
        };
        done += length as u64;
        if done > limit {
            return Err("nội dung lớn hơn cỡ đã khai trong file ZIP".into());
        }
        to.write_all(&buffer[..length])
            .map_err(|e| explain_io(&e))?;
        meter.add(length as u64)?;
    }
}

struct Source {
    path: PathBuf,
    /// Tên trong file ZIP, ngăn cách bằng `/`.
    name: String,
    is_dir: bool,
    size: u64,
    modified: u64,
}

fn sources(items: &[PathBuf]) -> Result<Vec<Source>, String> {
    let mut found = Vec::new();
    for item in items {
        let top = name_of(item);
        let info = fs::symlink_metadata(verbatim(item)).map_err(|e| explain_io(&e))?;
        if info.file_attributes() & OFFLINE != 0 {
            return Err(format!("{top} còn nằm trên đám mây, hãy tải về trước"));
        }
        if info.file_attributes() & crate::model::entry::REPARSE != 0 {
            return Err(format!("{top} là liên kết, hãy nén thư mục gốc của nó"));
        }
        found.push(Source {
            path: item.clone(),
            name: top.clone(),
            is_dir: info.is_dir(),
            size: info.file_size(),
            modified: info.last_write_time(),
        });
        if !info.is_dir() {
            continue;
        }
        let mut problem = None;
        walk(item, &mut |path, entry| {
            if entry.is_link() {
                return true; // Không đi vào junction và symlink.
            }
            let inside = path.strip_prefix(item).unwrap_or(path).to_str();
            let Some(inside) = inside.filter(|_| !entry.is_cloud()) else {
                problem = Some(format!(
                    "{} còn nằm trên đám mây hoặc có tên hỏng",
                    entry.name.to_string_lossy()
                ));
                return false;
            };
            found.push(Source {
                path: path.to_owned(),
                name: format!("{top}/{}", inside.replace('\\', "/")),
                is_dir: entry.is_dir(),
                size: entry.size,
                modified: entry.modified,
            });
            true
        })
        .map_err(|e| explain(e.code()))?;
        if let Some(problem) = problem {
            return Err(problem);
        }
    }
    Ok(found)
}

pub fn create<A: Ask>(engine: &mut Engine<A>, items: &[PathBuf], folder: &Path) -> Report {
    const FAIL: &str = "Không nén được";
    let folder = match gate::create_in(&engine.rules, folder) {
        Ok(folder) => folder,
        Err(reason) => return refused(FAIL, reason),
    };
    let items: Result<Vec<PathBuf>, String> = items.iter().map(|path| gate::real(path)).collect();
    let items = match items {
        Ok(items) if !items.is_empty() => items,
        Ok(_) => return Report::default(),
        Err(reason) => return refused(FAIL, reason),
    };
    let name = if let [item] = &items[..] {
        let name = name_of(item);
        let is_dir = item.is_dir();
        format!("{}.zip", names::split(&name, is_dir).0)
    } else {
        format!(
            "{}.zip",
            folder
                .file_name()
                .map_or("Nén".into(), |_| name_of(&folder))
        )
    };
    let work = "Nén";
    let target = folder.join(&name);
    let pairs: Vec<_> = items.iter().map(|p| (p.clone(), target.clone())).collect();
    let journal = Journal::start(work, &pairs);
    let result = pack(&mut engine.ask, &items, &folder, &name);
    let state = result.as_ref().err().cloned().unwrap_or(DONE.into());
    let end = result.as_ref().unwrap_or(&target).clone();
    let log: Vec<_> = items
        .into_iter()
        .map(|p| (p, end.clone(), state.clone()))
        .collect();
    journal.end(work, &log);
    match result {
        Ok(path) => {
            engine.history.add("nén", vec![Step::made(path.clone())]);
            Report {
                message: format!("Đã nén thành {} và kiểm tra lại đủ.", name_of(&path)),
                created: vec![path],
                ..Default::default()
            }
        }
        Err(reason) => refused(FAIL, reason),
    }
}

fn pack<A: Ask>(
    ask: &mut A,
    items: &[PathBuf],
    folder: &Path,
    name: &str,
) -> Result<PathBuf, String> {
    let sources = sources(items)?;
    let total = sources.iter().filter(|s| !s.is_dir).map(|s| s.size).sum();
    let (temporary, file) = Temporary::file(folder)?;
    let mut meter = Meter {
        ask,
        text: "Đang nén",
        done: 0,
        told: 0,
        total,
    };
    let zip_error = |error: zip::result::ZipError| match error {
        zip::result::ZipError::Io(error) => explain_io(&error),
        error => error.to_string(),
    };
    let mut writer = ZipWriter::new(BufWriter::with_capacity(1 << 20, file));
    let mut sizes = Vec::new();
    for source in &sources {
        let options = SimpleFileOptions::default()
            .last_modified_time(zip_time(source.modified))
            // Chừa chỗ cho file lớn thêm trong lúc nén.
            .large_file(source.size >= 0xF000_0000)
            .compression_method(
                if PACKED.contains(&extension(source.name.as_ref()).as_str()) {
                    CompressionMethod::Stored
                } else {
                    CompressionMethod::Deflated
                },
            );
        if source.is_dir {
            writer
                .add_directory(source.name.as_str(), options)
                .map_err(zip_error)?;
            sizes.push(0);
            continue;
        }
        let mut input = File::open(verbatim(&source.path))
            .map_err(|e| format!("{}: {}", name_of(&source.path), explain_io(&e)))?;
        writer
            .start_file(source.name.as_str(), options)
            .map_err(zip_error)?;
        let size = pump(&mut input, &mut writer, u64::MAX, &mut meter)
            .map_err(|reason| format!("{}: {reason}", name_of(&source.path)))?;
        sizes.push(size);
    }
    let file = writer
        .finish()
        .map_err(zip_error)?
        .into_inner()
        .map_err(|e| explain_io(e.error()))?;
    file.sync_all().map_err(|e| explain_io(&e))?;
    drop(file);

    // Mở lại và đọc hết: crate `zip` so mã CRC khi đọc tới cuối mỗi mục.
    meter.text = "Đang kiểm tra file nén";
    (meter.done, meter.told) = (0, 0);
    let file = File::open(verbatim(&temporary.path)).map_err(|e| explain_io(&e))?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(zip_error)?;
    if archive.len() != sources.len() {
        return Err("file nén vừa tạo bị thiếu mục".into());
    }
    for (index, size) in sizes.iter().enumerate() {
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        if entry.is_dir() {
            continue;
        }
        if pump(&mut entry, &mut io::sink(), u64::MAX, &mut meter)? != *size {
            return Err("file nén vừa tạo không khớp bản gốc".into());
        }
    }
    drop(archive);
    temporary.settle(folder, name)
}

fn zip_time(time: u64) -> DateTime {
    local_time(time)
        .and_then(|t| {
            let small = |value: u16| value as u8;
            DateTime::from_date_and_time(
                t.wYear,
                small(t.wMonth),
                small(t.wDay),
                small(t.wHour),
                small(t.wMinute),
                small(t.wSecond),
            )
            .ok()
        })
        .unwrap_or_default()
}

pub fn extract<A: Ask>(engine: &mut Engine<A>, file: &Path, folder: &Path) -> Report {
    const FAIL: &str = "Không giải nén được";
    let folder = match gate::create_in(&engine.rules, folder) {
        Ok(folder) => folder,
        Err(reason) => return refused(FAIL, reason),
    };
    let file = match gate::real(file) {
        Ok(file) => file,
        Err(reason) => return refused(FAIL, reason),
    };
    let name = name_of(&file);
    let name = names::split(&name, false).0.trim_end_matches(['.', ' ']);
    let name = if names::problem(name).is_none() {
        name
    } else {
        "Giải nén"
    };
    let work = "Giải nén";
    let target = folder.join(name);
    let journal = Journal::start(work, &[(file.clone(), target.clone())]);
    let result = unpack(&mut engine.ask, &file, &folder, name);
    let state = result.as_ref().err().cloned().unwrap_or(DONE.into());
    let end = result.as_ref().unwrap_or(&target).clone();
    journal.end(work, &[(file, end, state)]);
    match result {
        Ok(path) => {
            let count = measure(std::slice::from_ref(&path)).files;
            engine
                .history
                .add("giải nén", vec![Step::made(path.clone())]);
            Report {
                message: format!(
                    "Đã giải nén {} file vào {}.",
                    format::count(count),
                    name_of(&path)
                ),
                created: vec![path],
                ..Default::default()
            }
        }
        Err(reason) => refused(FAIL, reason),
    }
}

/// Tên thật của một mục: UTF-8 nếu đúng là UTF-8, không thì bảng mã của máy.
fn decode(raw: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(raw) {
        return text.to_owned();
    }
    let mut wide = vec![0; raw.len() * 2];
    // SAFETY: hai vùng nhớ mang theo độ dài của mình.
    let length = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            raw,
            Some(&mut wide),
        )
    };
    String::from_utf16_lossy(&wide[..length.max(0) as usize])
}

/// Các phần của đường dẫn trong ZIP, hoặc lỗi nếu nó có thể thoát ra ngoài thư mục đích.
fn safe_parts(name: &str) -> Result<Vec<&str>, String> {
    let parts: Vec<&str> = name
        .trim_end_matches(['/', '\\'])
        .split(['/', '\\'])
        .collect();
    match parts.iter().find(|part| names::problem(part).is_some()) {
        Some(_) => Err(format!("file ZIP có tên không an toàn: {name}")),
        None => Ok(parts),
    }
}

fn unpack<A: Ask>(ask: &mut A, file: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    let bad = |error: zip::result::ZipError| match error {
        zip::result::ZipError::Io(error) => explain_io(&error),
        error => format!("file ZIP hỏng hoặc không đọc được ({error})"),
    };
    let input = File::open(verbatim(file)).map_err(|e| explain_io(&e))?;
    let mut archive = ZipArchive::new(BufReader::with_capacity(1 << 20, input)).map_err(bad)?;

    // Xem hết mục lục trước khi tạo bất cứ thứ gì.
    let mut total = 0u64;
    let mut listed = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(bad)?;
        if entry.encrypted() {
            return Err("file ZIP có mật khẩu, bản này chưa hỗ trợ".into());
        }
        if entry.is_symlink() {
            return Err("file ZIP có chứa liên kết, không an toàn để giải nén".into());
        }
        let name = decode(entry.name_raw());
        safe_parts(&name)?;
        total = total.saturating_add(entry.size());
        listed.push((name, entry.is_dir(), entry.size(), entry.last_modified()));
    }
    if let Some(free) = volume::free_space(folder)
        && total > free
    {
        return Err(format!(
            "cần {}, ổ chỉ còn {}",
            format::size(total),
            format::size(free)
        ));
    }
    if listed
        .iter()
        .any(|entry| entry.2 > volume::largest_file(folder))
    {
        return Err("có file từ 4 GB trở lên, ổ đích (FAT32) không chứa được".into());
    }

    // Dấu "tải từ mạng": chép sang file giải nén để Windows vẫn cảnh báo khi mở file chạy.
    let origin = fs::read(format!("{}:Zone.Identifier", verbatim(file).display())).ok();
    let temporary = Temporary::folder(folder)?;
    let base = verbatim(&temporary.path);
    let mut meter = Meter {
        ask,
        text: "Đang giải nén",
        done: 0,
        told: 0,
        total,
    };
    let mut places = Places::default();
    for (index, (name, is_dir, size, time)) in listed.iter().enumerate() {
        let parts = safe_parts(name)?;
        let named = |reason: String| format!("{name}: {reason}");
        let inside = places.pick(&parts, *is_dir);
        let path = base.join(&inside);
        let parent = if *is_dir {
            Some(path.as_path())
        } else {
            path.parent()
        };
        if let Some(parent) = parent {
            fs::create_dir_all(parent).map_err(|e| named(explain_io(&e)))?;
        }
        if *is_dir {
            continue;
        }
        let mut entry = archive.by_index(index).map_err(bad)?;
        let mut output = File::options()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| named(explain_io(&e)))?;
        // Đọc tới cuối thì crate `zip` so mã CRC; sai là báo lỗi ở đây.
        let written = pump(&mut entry, &mut output, *size, &mut meter).map_err(named)?;
        if written != *size {
            return Err(named("thiếu nội dung".into()));
        }
        if let Some(time) = time.as_ref().and_then(system_time) {
            let _ = output.set_times(FileTimes::new().set_modified(time));
        }
        drop(output);
        if let Some(origin) = &origin {
            let _ = fs::write(format!("{}:Zone.Identifier", path.display()), origin);
        }
    }
    drop(archive);
    temporary.settle(folder, name)
}

/// Chỗ ghi từng mục. Hai file chỉ khác chữ hoa thường thì file sau thành `(2)`.
#[derive(Default)]
struct Places {
    files: HashSet<String>,
    folders: HashMap<String, String>,
}

impl Places {
    fn pick(&mut self, parts: &[&str], is_dir: bool) -> String {
        let (last, parents) = if is_dir {
            (None, parts)
        } else {
            (parts.last(), &parts[..parts.len().saturating_sub(1)])
        };
        let mut path = String::new();
        for part in parents {
            let wanted = join(&path, part);
            let key = wanted.to_lowercase();
            if let Some(known) = self.folders.get(&key) {
                path = known.clone();
                continue;
            }
            let name = names::free(part, true, |name| {
                self.files.contains(&join(&path, name).to_lowercase())
            });
            path = join(&path, &name);
            self.folders.insert(key, path.clone());
        }
        let Some(last) = last else { return path };
        let name = names::free(last, false, |name| {
            let key = join(&path, name).to_lowercase();
            self.files.contains(&key) || self.folders.values().any(|f| f.to_lowercase() == key)
        });
        path = join(&path, &name);
        self.files.insert(path.to_lowercase());
        path
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}\\{name}")
    }
}

/// Ngày trong ZIP là giờ máy, không ghi múi giờ.
fn system_time(time: &DateTime) -> Option<SystemTime> {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime},
    };
    const UNIX_IN_FILETIME: u64 = 116_444_736_000_000_000;
    let local = SYSTEMTIME {
        wYear: time.year(),
        wMonth: time.month().into(),
        wDay: time.day().into(),
        wHour: time.hour().into(),
        wMinute: time.minute().into(),
        wSecond: time.second().into(),
        ..Default::default()
    };
    let (mut utc, mut stamp) = (SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: mọi con trỏ là biến cục bộ.
    unsafe {
        TzSpecificLocalTimeToSystemTime(None, &local, &mut utc).ok()?;
        SystemTimeToFileTime(&utc, &mut stamp).ok()?;
    }
    let ticks = (u64::from(stamp.dwHighDateTime) << 32 | u64::from(stamp.dwLowDateTime))
        .checked_sub(UNIX_IN_FILETIME)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_nanos(ticks.checked_mul(100)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_thoat_ra_ngoai() {
        for bad in [
            "../a",
            "a/../../b",
            "/a",
            "C:/a",
            "a:b",
            "a//b",
            r"..\a",
            r"\\may\a",
            "nul",
            "a/con.txt",
            "",
            "a.",
            "x/ ",
        ] {
            assert!(safe_parts(bad).is_err(), "{bad}");
        }
        assert_eq!(safe_parts("a/b/").unwrap(), ["a", "b"]);
        assert_eq!(safe_parts(r"a\Hóa đơn.pdf").unwrap(), ["a", "Hóa đơn.pdf"]);
    }

    #[test]
    fn trung_ten_khac_chu_hoa() {
        let mut places = Places::default();
        assert_eq!(places.pick(&["A.txt"], false), "A.txt");
        assert_eq!(places.pick(&["a.txt"], false), "a (2).txt");
        assert_eq!(places.pick(&["B", "x"], false), r"B\x");
        assert_eq!(places.pick(&["b", "x"], false), r"B\x (2)");
        assert_eq!(places.pick(&["b"], false), "b (2)");
        assert_eq!(places.pick(&["a.txt", "y"], false), r"a.txt (2)\y");
    }
}
