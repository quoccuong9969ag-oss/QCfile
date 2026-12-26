//! Đi giữa các thư mục và các tab, ghim, sắp xếp, giao việc.

use std::path::{Path, PathBuf};

use super::{App, list};
use crate::{
    model::{entry::Column, history::Tab},
    ops::Job,
};

impl App {
    pub fn go(&mut self, path: PathBuf) {
        if path == self.folder() {
            return self.refresh();
        }
        self.tabs[self.active].go(path);
        self.arrived();
    }

    /// Đã đổi thư mục hoặc đổi tab.
    pub fn arrived(&mut self) {
        self.name_next = false;
        self.message.clear();
        self.show_tabs();
        self.mark_place();
        self.load();
    }

    pub fn up(&mut self) {
        let folder = self.folder();
        if let Some(parent) = folder
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            // Đứng sẵn ở thư mục vừa ra, để đi vào lại được ngay.
            self.select_next = folder
                .file_name()
                .map(ToOwned::to_owned)
                .into_iter()
                .collect();
            self.go(parent.to_owned());
        }
    }

    pub fn step(&mut self, back: bool) {
        let old = self.folder();
        let tab = &mut self.tabs[self.active];
        if if back {
            tab.go_back()
        } else {
            tab.go_forward()
        } {
            if old.parent() == Some(tab.path()) {
                self.select_next = old.file_name().map(ToOwned::to_owned).into_iter().collect();
            }
            self.arrived();
        }
    }

    pub fn new_tab(&mut self, path: PathBuf) {
        self.active += 1;
        self.tabs.insert(self.active, Tab::new(path));
        self.arrived();
    }

    pub fn switch_tab(&mut self, index: usize) {
        if index < self.tabs.len() && index != self.active {
            self.active = index;
            self.arrived();
        }
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            return self.say("Đây là tab cuối cùng. Bấm X ở góc cửa sổ để thoát.");
        }
        let is_current = index == self.active;
        self.tabs.remove(index);
        if index < self.active || self.active == self.tabs.len() {
            self.active -= 1;
        }
        if is_current {
            self.arrived();
        } else {
            self.show_tabs();
        }
    }

    pub fn show_tabs(&self) {
        let names: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| {
                let path = tab.path();
                let name = path
                    .file_name()
                    .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
                if name.chars().count() > 24 {
                    // Dấu & trong tên thư mục phải viết đôi mới hiện ra.
                    name.chars()
                        .take(23)
                        .chain(['…'])
                        .collect::<String>()
                        .replace('&', "&&")
                } else {
                    name.replace('&', "&&")
                }
            })
            .collect();
        self.ui.set_tabs(&names, self.active);
    }

    pub fn show_banner(&mut self) {
        let folder = self.settings.sandbox.display();
        let text = self.settings.sandbox_on.then(|| {
            if self.settings.sandbox.as_os_str().is_empty() {
                "Chế độ thử: chưa chọn thư mục thử nên chỉ xem được. Bấm vào đây để chọn.".into()
            } else {
                format!("Chế độ thử: chỉ sửa được trong {folder}. Bấm vào đây để chọn chỗ khác.")
            }
        });
        self.ui.set_banner(text.as_deref());
    }

    pub fn pin(&mut self, path: &Path, on: bool) {
        self.settings.pins.retain(|pin| pin != path);
        if on {
            self.settings.pins.push(path.to_owned());
        }
        self.show_places();
        self.save();
    }

    /// Giao việc cho luồng thao tác. Trả về số thứ tự của việc, so với `App::finished`.
    pub fn submit(&mut self, job: Job, clipboard: u32) -> u64 {
        self.busy += 1;
        self.submitted += 1;
        self.say(if self.busy > 1 {
            "Đã xếp hàng, chờ việc trước xong."
        } else {
            "Đang làm..."
        });
        self.worker.run(job, clipboard);
        self.submitted
    }

    pub fn sort_by(&mut self, column: usize) {
        let Some(column) = Column::ALL.get(column).copied() else {
            return;
        };
        let sort = &mut self.settings.sort;
        if sort.column == column {
            sort.descending = !sort.descending;
        } else {
            sort.column = column;
            // Ngày và cỡ: bấm lần đầu thì mới nhất, lớn nhất lên trên.
            sort.descending = matches!(column, Column::Modified | Column::Size);
        }
        self.ui.set_sort(self.settings.sort);
        list::rearrange(self.ui, &self.view());
    }
}
