//! File của chính QCfile: cài đặt và nhật ký, trong `%LOCALAPPDATA%\QCfile`.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows::Win32::UI::Shell::FOLDERID_LocalAppData;

use crate::win::{known_folder, now};

const KEEP: Duration = Duration::from_secs(90 * 24 * 3600);

/// Bài thử đặt `QCFILE_DU_LIEU` để không đụng dữ liệu thật.
pub fn folder() -> Option<PathBuf> {
    if let Some(path) = env::var_os("QCFILE_DU_LIEU") {
        return Some(path.into());
    }
    Some(known_folder(&FOLDERID_LocalAppData)?.join("QCfile"))
}

pub fn settings_file() -> Option<PathBuf> {
    Some(folder()?.join("cai-dat.txt"))
}

/// Ghi ra file mới rồi mới thay file cũ, để mất điện giữa chừng không làm hỏng cài đặt.
pub fn write_settings(text: &str) -> std::io::Result<()> {
    let path = settings_file().ok_or(std::io::ErrorKind::NotFound)?;
    if fs::read_to_string(&path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let fresh = path.with_extension("moi");
    let mut file = fs::File::create(&fresh)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&fresh, &path)
}

fn journal_folder() -> Option<PathBuf> {
    Some(folder()?.join("nhat-ky"))
}

pub fn journal_file() -> Option<PathBuf> {
    let now = now();
    Some(journal_folder()?.join(format!("{}-{:02}.tsv", now.wYear, now.wMonth)))
}

fn journal_files() -> Vec<PathBuf> {
    let Some(entries) = journal_folder().and_then(|folder| fs::read_dir(folder).ok()) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "tsv"))
        .collect();
    files.sort();
    files
}

/// Xóa nhật ký quá 90 ngày, hoặc toàn bộ.
pub fn clean_journal(everything: bool) {
    for file in journal_files() {
        let is_old = fs::metadata(&file)
            .and_then(|info| info.modified())
            .is_ok_and(|time| {
                SystemTime::now()
                    .duration_since(time)
                    .is_ok_and(|age| age > KEEP)
            });
        if everything || is_old {
            let _ = fs::remove_file(file);
        }
    }
}

const START: &str = "BẮT ĐẦU";
const END: &str = "HẾT";

/// Nhật ký của một thao tác. Dòng bắt đầu được đẩy xuống ổ trước khi làm.
pub struct Journal {
    id: String,
}

impl Journal {
    /// `items` là các cặp nguồn, đích.
    pub fn start(work: &str, items: &[(PathBuf, PathBuf)]) -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_micros());
        let journal = Self {
            id: format!("{time:x}"),
        };
        let mut text = String::new();
        for (from, to) in items {
            text += &journal.line(START, work, from, to);
        }
        let _ = append(&text, true);
        journal
    }

    fn line(&self, state: &str, work: &str, from: &Path, to: &Path) -> String {
        let t = now();
        format!(
            "{:02}/{:02}/{} {:02}:{:02}:{:02}\t{}\t{state}\t{work}\t{}\t{}\r\n",
            t.wDay,
            t.wMonth,
            t.wYear,
            t.wHour,
            t.wMinute,
            t.wSecond,
            self.id,
            from.display(),
            to.display()
        )
    }

    /// Kết quả từng mục: `state` là `XONG` hoặc lý do không làm được.
    pub fn end(self, work: &str, results: &[(PathBuf, PathBuf, String)]) {
        let mut text = String::new();
        for (from, to, state) in results {
            text += &self.line(state, work, from, to);
        }
        text += &self.line(END, work, Path::new(""), Path::new(""));
        let _ = append(&text, false);
    }
}

fn append(text: &str, flush: bool) -> std::io::Result<()> {
    let path = journal_file().ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let is_new = !path.exists();
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?;
    if is_new {
        // Dấu BOM để Notepad và Excel đọc đúng tiếng Việt.
        file.write_all("\u{feff}Giờ\tMã\tKết quả\tViệc\tTừ\tTới\r\n".as_bytes())?;
    }
    file.write_all(text.as_bytes())?;
    if flush { file.sync_data() } else { Ok(()) }
}

/// Một việc lần trước chưa ghi là đã xong: app bị tắt ngang hoặc mất điện.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfinished {
    pub id: String,
    pub work: String,
    pub items: Vec<(PathBuf, PathBuf)>,
}

/// Tìm trong hai file nhật ký gần nhất, rồi đánh dấu là đã báo.
pub fn take_unfinished() -> Vec<Unfinished> {
    let files = journal_files();
    let text: String = files
        .iter()
        .rev()
        .take(2)
        .rev()
        .filter_map(|file| fs::read_to_string(file).ok())
        .collect();
    let found = unfinished(&text);
    for item in &found {
        let journal = Journal {
            id: item.id.clone(),
        };
        let _ = append(
            &journal.line(END, "đã báo", Path::new(""), Path::new("")),
            false,
        );
    }
    found
}

fn unfinished(text: &str) -> Vec<Unfinished> {
    let mut open: Vec<Unfinished> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [_, id, state, work, from, to] = fields[..] else {
            continue;
        };
        if state == END {
            open.retain(|item| item.id != id);
        } else if state == START {
            let pair = (PathBuf::from(from), PathBuf::from(to));
            match open.iter_mut().find(|item| item.id == id) {
                Some(item) => item.items.push(pair),
                None => open.push(Unfinished {
                    id: id.to_owned(),
                    work: work.to_owned(),
                    items: vec![pair],
                }),
            }
        }
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viec_chua_xong() {
        let text = "x\t1\tBẮT ĐẦU\tChép\ta\tb\r\nx\t2\tBẮT ĐẦU\tXóa\tc\t\r\n\
                    x\t1\tXONG\tChép\ta\tb\r\nx\t1\tHẾT\tChép\t\t\r\nx\t2\tXONG\tXóa\tc\t\r\n";
        let found = unfinished(text);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].work.as_str(), found[0].items.len()), ("Xóa", 1));
    }
}
