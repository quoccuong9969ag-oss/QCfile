//! Tìm theo tên, nội dung, ngày, cỡ trong mọi thư mục con. Chỉ đọc, không đi theo junction hay symlink.

use std::{
    collections::VecDeque,
    ffi::OsString,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use super::{content, read};
use crate::model::{
    entry::Entry,
    text::{fold, matches},
    view::View,
};

/// Quá số này thì dừng: danh sách dài hơn không ai xem hết.
pub const LIMIT: usize = 10_000;
const PAUSE: Duration = Duration::from_millis(250);

/// Một phần kết quả, gửi đều đều trong lúc tìm.
#[derive(Debug, Default)]
pub struct Part {
    pub entries: Vec<Entry>,
    /// Mục nằm ngay trong thư mục, tên không khớp nhưng nội dung có chữ cần tìm.
    pub inside: Vec<OsString>,
    /// Số mục đã xem tới lúc này.
    pub seen: u64,
    pub is_last: bool,
    /// Có quá nhiều kết quả nên không tìm hết.
    pub is_cut: bool,
    /// Số thư mục Windows không cho đọc.
    pub unread: u64,
    /// Số file có thể có chữ cần tìm mà không mở được.
    pub unopened: u64,
}

/// Tìm các mục nằm sâu hơn `folder` một cấp trở lên; mục nằm ngay trong `folder` thì danh sách đã
/// có, chỉ cần báo mục nào có chữ trong nội dung. Thư mục ở gần được tìm trước.
/// Tìm trong nội dung thì luồng gọi phải bật COM.
pub fn search(folder: &Path, view: &View, stop: &AtomicBool, send: &mut dyn FnMut(Part)) {
    let query = fold(&view.filter);
    let reads_text = view.find.content && view.has_words();
    let mut part = Part::default();
    let mut total = 0;
    let mut sent = Instant::now();
    let mut waiting = VecDeque::from([OsString::new()]);
    while let Some(inside) = waiting.pop_front() {
        let is_top = inside.is_empty();
        let entries = match read(&folder.join(&inside)) {
            Ok(entries) => entries,
            Err(_) => {
                part.unread += 1;
                continue;
            }
        };
        for entry in entries {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if sent.elapsed() > PAUSE {
                sent = Instant::now();
                send(part.cut());
            }
            if !entry.is_shown(view.show_hidden) {
                continue;
            }
            part.seen += 1;
            let mut entry = if is_top { entry } else { entry.within(&inside) };
            if entry.is_dir() && !entry.is_link() {
                waiting.push_back(entry.name.clone());
            }
            if !view.find.fits(&entry, &view.days) {
                continue;
            }
            if !matches(&entry.key, &query) {
                if !reads_text {
                    continue;
                }
                match content::contains(&folder.join(&entry.name), &entry, &query) {
                    Some(true) => entry.has_text = true,
                    Some(false) => continue,
                    None => {
                        part.unopened += 1;
                        continue;
                    }
                }
            }
            if is_top {
                if entry.has_text {
                    part.inside.push(entry.name);
                }
                continue;
            }
            part.entries.push(entry);
            total += 1;
            if total == LIMIT {
                part.is_cut = true;
                waiting.clear();
                break;
            }
        }
    }
    part.is_last = true;
    send(part);
}

impl Part {
    /// Lấy phần đã tìm được để gửi đi, giữ lại các số đếm.
    fn cut(&mut self) -> Self {
        let next = Self {
            seen: self.seen,
            unread: self.unread,
            unopened: self.unopened,
            is_cut: self.is_cut,
            ..Self::default()
        };
        std::mem::replace(self, next)
    }
}
