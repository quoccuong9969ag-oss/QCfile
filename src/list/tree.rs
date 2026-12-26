//! Đi hết một cây thư mục mà không theo junction hay symlink.

use std::{
    ffi::OsString,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use windows::core::Result;

use super::read;
use crate::model::{entry::Entry, text::natural};

/// Gọi `each` cho mọi mục bên trong `folder`, cha trước con. `each` trả về `false` là dừng.
pub fn walk(folder: &Path, each: &mut dyn FnMut(&Path, &Entry) -> bool) -> Result<bool> {
    let mut waiting: Vec<PathBuf> = vec![folder.to_owned()];
    while let Some(folder) = waiting.pop() {
        for entry in read(&folder)? {
            let path = folder.join(&entry.name);
            if !each(&path, &entry) {
                return Ok(false);
            }
            if entry.is_dir() && !entry.is_link() {
                waiting.push(path);
            }
        }
    }
    Ok(true)
}

/// Thư mục con ngay bên trong, xếp theo tên, và thư mục đó có thư mục con nữa không.
pub fn branches(folder: &Path, show_hidden: bool) -> Vec<(OsString, bool)> {
    /// Xem trước bên trong từng thư mục con không quá chừng này; hết giờ thì coi như có.
    const PATIENCE: Duration = Duration::from_millis(300);
    let is_branch = |entry: &Entry| entry.is_dir() && entry.is_shown(show_hidden);
    let mut found = read(folder).unwrap_or_default();
    found.retain(is_branch);
    found.sort_by(|a, b| natural(&a.key, &b.key));
    let start = Instant::now();
    found
        .into_iter()
        .map(|entry| {
            let has_more = start.elapsed() > PATIENCE
                || entry.is_cloud()
                || read(&folder.join(&entry.name)).is_ok_and(|inside| inside.iter().any(is_branch));
            (entry.name, has_more)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Measure {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub largest: u64,
}

impl Measure {
    pub fn add(&mut self, entry: &Entry) {
        if entry.is_dir() {
            self.folders += 1;
        } else {
            self.files += 1;
            self.bytes += entry.size;
            self.largest = self.largest.max(entry.size);
        }
    }
}

/// Dấu của nội dung một thư mục: đường dẫn, cỡ và ngày sửa của mọi file bên trong.
/// Dùng để biết bản chép có bị sửa sau đó không.
pub fn signature(folder: &Path) -> Result<u64> {
    let mut found = Vec::new();
    walk(folder, &mut |path, entry| {
        let inside = path.strip_prefix(folder).unwrap_or(path).to_owned();
        // Windows tự đổi ngày sửa của thư mục khi bên trong thay đổi, nên không so ngày thư mục.
        found.push((
            inside,
            (!entry.is_dir()).then_some((entry.size, entry.modified)),
        ));
        true
    })?;
    found.sort();
    let mut hasher = DefaultHasher::new();
    found.hash(&mut hasher);
    Ok(hasher.finish())
}
