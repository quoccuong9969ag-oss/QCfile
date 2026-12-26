//! Đọc dần tác giả, kích thước ảnh, độ dài cho các cột tương ứng, chỉ khi người dùng cần tới.

use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

use super::{App, Event, list};
use crate::{
    list::details::read,
    model::{
        entry::{Column, More},
        place,
    },
};

/// Một phần chi tiết đã đọc.
pub struct Batch {
    run: u64,
    folder: PathBuf,
    details: Vec<(OsString, More)>,
    is_last: bool,
}

#[derive(Default)]
pub struct Reading {
    run: u64,
    stop: Arc<AtomicBool>,
}

impl App {
    /// Danh sách có đang được sắp hay chia nhóm theo thứ phải đọc từng file mới biết không.
    fn needs_order(&self) -> bool {
        let settings = &self.settings;
        settings.sort.column.needs_reading() || settings.group.is_some_and(Column::needs_reading)
    }

    pub fn read_details(&mut self) {
        const PAUSE: Duration = Duration::from_millis(250);
        self.reading.stop.store(true, Ordering::Relaxed);
        let is_shown = |column: &Column| {
            column.needs_reading()
                && self.settings.shown[*column as usize]
                && self.settings.icons.tile().is_none()
        };
        let folder = self.folder();
        let wanted = self.needs_order() || Column::ALL.iter().any(is_shown);
        if !wanted || place::is_virtual(&folder) || folder != list::folder() {
            return;
        }
        let names = list::without_details();
        if names.is_empty() {
            return;
        }
        let stop = Arc::<AtomicBool>::default();
        self.reading = Reading {
            run: self.reading.run + 1,
            stop: stop.clone(),
        };
        let (run, mail) = (self.reading.run, self.mail.clone());
        let _ = thread::Builder::new()
            .name("chi-tiet".into())
            .spawn(move || {
                // SAFETY: bật COM cho luồng này, tắt lại khi xong.
                let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                let mut details = Vec::new();
                let mut sent = Instant::now();
                let last = names.len() - 1;
                for (index, name) in names.into_iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let more = read(&folder.join(&name));
                    details.push((name, more));
                    if index == last || sent.elapsed() > PAUSE {
                        sent = Instant::now();
                        mail.send(Event::Details(Batch {
                            run,
                            folder: folder.clone(),
                            details: std::mem::take(&mut details),
                            is_last: index == last,
                        }));
                    }
                }
                if com {
                    // SAFETY: đi cặp với lần bật thành công.
                    unsafe { CoUninitialize() };
                }
            });
    }

    pub fn detailed(&mut self, batch: Batch) {
        if batch.run != self.reading.run {
            return;
        }
        list::set_details(self.ui, &batch.folder, batch.details);
        // Sắp lại lúc này sẽ đóng ô đang gõ tên: để lần đọc sau.
        if batch.is_last && self.needs_order() && self.editing.is_none() {
            list::arrange_again(self.ui, &self.view());
        }
    }
}
