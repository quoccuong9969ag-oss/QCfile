//! Nén và giải nén ZIP (PLAN.md, B7). Chỉ xóa thứ chính thao tác này vừa tạo.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter, write::SimpleFileOptions};

use super::{
    Ask, Report,
    engine::{DONE, Engine, exists, name_of, refused},
    gate,
    own::Journal,
    shell::rename,
    transfer::random,
    undo::Step,
};
use crate::{
    list::tree::walk,
    model::{entry::extension, names},
    win::{explain, explain_io, local_time, verbatim},
};

/// Loại đã nén sẵn: nén nữa chỉ tốn thời gian.
const PACKED: [&str; 18] = [
    "7z", "aac", "avi", "docx", "gz", "heic", "jpeg", "jpg", "mkv", "mov", "mp3", "mp4", "png",
    "pptx", "rar", "webp", "xlsx", "zip",
];
const OFFLINE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

/// File hoặc thư mục tạm, tự xóa nếu thao tác không xong.
pub(super) struct Temporary {
    pub(super) path: PathBuf,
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
    pub(super) fn folder(folder: &Path) -> Result<Self, String> {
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
    pub(super) fn settle(mut self, folder: &Path, name: &str) -> Result<PathBuf, String> {
        let name = names::free(name, self.is_dir, |name| exists(&folder.join(name)));
        let path = folder.join(name);
        rename(&self.path, &path).map_err(|e| explain(e.code()))?;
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
pub(super) struct Meter<'a, A: Ask> {
    pub(super) ask: &'a mut A,
    pub(super) text: &'a str,
    pub(super) done: u64,
    pub(super) told: u64,
    pub(super) total: u64,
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
pub(super) fn pump<A: Ask>(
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
    // Kết quả tìm có thể gồm hai file cùng tên ở hai thư mục; trong ZIP chúng sẽ đè nhau.
    let mut used = HashSet::new();
    if let Some(item) = items
        .iter()
        .find(|item| !used.insert(name_of(item).to_lowercase()))
    {
        let reason = format!(
            "Có hai mục cùng tên {}, hãy nén riêng từng mục.",
            name_of(item)
        );
        return refused(FAIL, reason);
    }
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
