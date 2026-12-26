//! Đi giữa các thư mục và các tab, ghim, sắp xếp, giao việc.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::{App, preview};
use crate::{
    model::{history::Tab, place},
    ops::Job,
};

/// Tên của thư mục trong danh sách của nơi chứa nó. Trong This PC, ổ đĩa mang cả đường dẫn.
fn name_in_parent(folder: &Path) -> OsString {
    folder.file_name().unwrap_or(folder.as_os_str()).to_owned()
}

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
        if let Some(parent) = place::parent(&folder) {
            // Đứng sẵn ở thư mục vừa ra, để đi vào lại được ngay.
            self.select_next = vec![name_in_parent(&folder)];
            self.go(parent);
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
            if place::parent(&old).as_deref() == Some(tab.path()) {
                self.select_next = vec![name_in_parent(&old)];
            }
            self.arrived();
        }
    }

    pub fn new_tab(&mut self, path: PathBuf) {
        self.active += 1;
        self.tabs.insert(self.active, Tab::new(path));
        self.arrived();
    }

    /// App khác nhờ mở: tab nào đang ở đó thì dùng lại, không mở thêm.
    pub fn show_folder(&mut self, path: PathBuf) {
        let known = |tab: &Tab| place::is_same(tab.path(), &path);
        if known(self.tab()) {
            self.refresh();
        } else if let Some(index) = self.tabs.iter().position(known) {
            self.switch_tab(index);
        } else {
            self.new_tab(path);
        }
    }

    /// Mở thư mục chứa các mục này và chọn sẵn chúng.
    pub fn show_items(&mut self, items: &[PathBuf]) {
        let Some(folder) = items.first().and_then(|item| item.parent()) else {
            return;
        };
        self.select_next = items
            .iter()
            .filter_map(|item| Some(item.file_name()?.to_owned()))
            .collect();
        let folder = folder.to_owned();
        // Đang lọc hay tìm thì mục cần chọn có thể bị che.
        for tab in &mut self.tabs {
            if place::is_same(tab.path(), &folder) {
                tab.clear_filter();
            }
        }
        self.show_folder(folder);
        self.ui.focus_list();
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
                let name = place::title(tab.path());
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
        preview::let_go();
        self.worker.run(job, clipboard);
        self.submitted
    }
}
