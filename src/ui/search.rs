//! Tìm trong thư mục con khi gõ vào ô lọc. Mục ngay trong thư mục hiện liền, mục ở sâu hơn hiện dần.

use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

use super::{App, Event, list};
use crate::{
    list::search::{LIMIT, Part, search},
    model::{
        entry::Entry,
        format,
        text::fold,
        view::{Find, View},
    },
};

/// Chờ người dùng gõ xong rồi mới đọc ổ đĩa.
const WAIT: Duration = Duration::from_millis(300);

/// Thư mục, chữ cần tìm, các điều kiện, có xem file ẩn không.
type Asked = (PathBuf, String, Find, bool);

fn asked(folder: PathBuf, view: &View) -> Option<Asked> {
    view.is_deep()
        .then(|| (folder, fold(&view.filter), view.find, view.show_hidden))
}

#[derive(Default)]
pub struct Search {
    /// `None` là không tìm.
    asked: Option<Asked>,
    run: u64,
    stop: Arc<AtomicBool>,
    /// Kết quả của lần tìm lại, giữ tới khi xong mới thay để danh sách không nháy.
    quiet: Option<(Vec<Entry>, Vec<OsString>)>,
    has_shown: bool,
    /// File đã đổi nên phải tìm lại ở lần đọc thư mục tới.
    pub again: bool,
    /// Các mục cần chọn khi lần tìm lại xong.
    pub select: Vec<OsString>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl App {
    /// Bắt đầu, bỏ hoặc giữ việc tìm cho khớp với thư mục và chữ đang gõ.
    pub fn update_search(&mut self) {
        let view = self.view();
        let wanted = asked(self.folder(), &view);
        let same = wanted == self.search.asked;
        if same && !(self.search.again && wanted.is_some()) {
            return;
        }
        self.search.stop.store(true, Ordering::Relaxed);
        self.search.stop = Arc::default();
        self.search.run += 1;
        self.search.again = false;
        self.search.has_shown = false;
        self.search.quiet = same.then(Default::default);
        self.search.asked = wanted.clone();
        self.fit_columns();
        let Some((folder, ..)) = wanted else {
            self.search.select.clear();
            return;
        };
        let (run, stop, mail) = (self.search.run, self.search.stop.clone(), self.mail.clone());
        let _ = thread::Builder::new()
            .name("tim-kiem".into())
            .spawn(move || {
                thread::sleep(WAIT);
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                // SAFETY: bật COM cho luồng này để lấy chữ trong PDF, tắt lại khi xong.
                let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                search(&folder, &view, &stop, &mut |part| {
                    mail.send(Event::Found { run, part });
                });
                if com {
                    // SAFETY: đi cặp với lần bật thành công.
                    unsafe { CoUninitialize() };
                }
            });
    }

    pub fn found(&mut self, run: u64, part: Part) {
        // Đang chuyển sang tab hay thư mục khác thì kết quả này không còn đúng chỗ.
        let fits =
            self.search.asked.is_some() && self.search.asked == asked(self.folder(), &self.view());
        if run != self.search.run || !fits {
            return;
        }
        if self.editing.is_some() {
            // Thay danh sách lúc này sẽ đóng ô đang gõ tên: tìm lại sau khi gõ xong.
            self.search.stop.store(true, Ordering::Relaxed);
            self.search.run += 1;
            self.search.again = true;
            self.stale = true;
            return;
        }
        let view = self.view();
        let is_quiet = self.search.quiet.is_some();
        if let Some(kept) = &mut self.search.quiet {
            kept.0.extend(part.entries);
            kept.1.extend(part.inside);
            if part.is_last {
                let (entries, inside) = std::mem::take(kept);
                let select = std::mem::take(&mut self.search.select);
                list::show_found(self.ui, entries, inside, false, &view, &select);
                self.search.quiet = None;
            }
        } else {
            let first = !std::mem::replace(&mut self.search.has_shown, true);
            if first || !part.entries.is_empty() || !part.inside.is_empty() {
                list::show_found(self.ui, part.entries, part.inside, !first, &view, &[]);
            }
        }
        if part.is_last {
            self.read_details();
        }
        if is_quiet || self.busy > 0 {
            return self.show_status(); // Giữ lời báo của việc vừa làm, ví dụ "Ctrl+Z để hoàn tác".
        }
        let seen = format::count(part.seen);
        let mut text = if part.is_cut {
            format!(
                "Chỉ hiện {} kết quả đầu trong thư mục con, hãy gõ thêm chữ.",
                format::count(LIMIT as u64)
            )
        } else if part.is_last {
            format!("Đã tìm xong trong mọi thư mục con ({seen} mục).")
        } else {
            format!("Đang tìm trong thư mục con, đã xem {seen} mục. Esc để dừng.")
        };
        if part.is_last && part.unread > 0 {
            text += &format!(
                " Windows không cho đọc {} thư mục.",
                format::count(part.unread)
            );
        }
        if part.is_last && part.unopened > 0 {
            text += &format!(
                " Không đọc được bên trong {} file.",
                format::count(part.unopened)
            );
        }
        let limits = view.find.describe();
        if !limits.is_empty() {
            text = format!("Điều kiện: {limits}. {text}");
        }
        self.say(text);
    }
}
