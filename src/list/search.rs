//! Tìm theo tên trong mọi thư mục con. Chỉ đọc, không đi theo junction hay symlink.

use std::{
    collections::VecDeque,
    ffi::OsString,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use super::read;
use crate::model::{entry::Entry, text::matches};

/// Quá số này thì dừng: danh sách dài hơn không ai xem hết.
pub const LIMIT: usize = 10_000;
const PAUSE: Duration = Duration::from_millis(250);

/// Một phần kết quả, gửi đều đều trong lúc tìm.
#[derive(Debug, Default)]
pub struct Part {
    pub entries: Vec<Entry>,
    /// Số mục đã xem tới lúc này.
    pub seen: u64,
    pub is_last: bool,
    /// Có quá nhiều kết quả nên không tìm hết.
    pub is_cut: bool,
    /// Số thư mục Windows không cho đọc.
    pub unread: u64,
}

/// Tìm các mục nằm sâu hơn `folder` một cấp trở lên; mục nằm ngay trong `folder` thì danh sách đã
/// có. `query` đã bỏ dấu. Thư mục ở gần được tìm trước.
pub fn search(
    folder: &Path,
    query: &str,
    show_hidden: bool,
    stop: &AtomicBool,
    send: &mut dyn FnMut(Part),
) {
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
        if stop.load(Ordering::Relaxed) {
            return;
        }
        for entry in entries {
            if !entry.is_shown(show_hidden) {
                continue;
            }
            part.seen += 1;
            let entry = if is_top { entry } else { entry.within(&inside) };
            if entry.is_dir() && !entry.is_link() {
                waiting.push_back(entry.name.clone());
            }
            if !is_top && matches(&entry.key, query) {
                part.entries.push(entry);
                total += 1;
                if total == LIMIT {
                    part.is_cut = true;
                    waiting.clear();
                    break;
                }
            }
        }
        if sent.elapsed() > PAUSE {
            sent = Instant::now();
            let next = Part {
                seen: part.seen,
                unread: part.unread,
                is_cut: part.is_cut,
                ..Default::default()
            };
            send(std::mem::replace(&mut part, next));
        }
    }
    part.is_last = true;
    send(part);
}
