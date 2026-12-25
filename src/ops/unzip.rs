//! Giải nén ZIP (PLAN.md, B7). Xem hết mục lục rồi mới ghi, ghi vào thư mục tạm rồi mới đổi tên.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, FileTimes},
    io::BufReader,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use zip::{DateTime, ZipArchive};

use super::{
    Ask, Report,
    engine::{DONE, Engine, measure, name_of, refused},
    gate,
    own::Journal,
    undo::Step,
    zip::{Meter, Temporary, pump},
};
use crate::{
    model::{format, names},
    win::{explain_io, verbatim, volume},
};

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
