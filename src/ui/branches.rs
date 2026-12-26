//! Bung thư mục con trong cột trái. Thư mục con chỉ được đọc khi người dùng bung ra, ở luồng khác.

use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    thread,
};

use windows::Win32::UI::Controls::{
    HTREEITEM, NMTREEVIEWW, TVE_EXPAND, TVIF_CHILDREN, TVITEMEXW_CHILDREN, TVITEMW, TVM_DELETEITEM,
    TVM_EXPAND, TVM_SETITEMW,
};

use super::{
    App, Event,
    controls::{Ui, send},
    icons,
    places::{Level, Place, children, index_of, insert, items},
    with,
};
use crate::{list::tree::branches, model::entry::Entry};

/// Tên các thư mục con, và thư mục đó có thư mục con nữa không.
pub type Found = Vec<(OsString, bool)>;

#[derive(Default)]
pub struct Branches {
    /// Các thư mục người dùng đã bung, để bung lại khi cột trái được dựng lại.
    open: HashSet<PathBuf>,
    /// Các dòng đã có thư mục con.
    loaded: HashMap<isize, Found>,
    /// Các dòng đang chờ đọc. Dòng đã xóa thì không còn ở đây, nên kết quả tới muộn bị bỏ qua.
    waiting: HashSet<isize>,
}

impl Branches {
    pub fn restart(&mut self) {
        self.loaded.clear();
        self.waiting.clear();
    }
    fn forget(&mut self, ui: Ui, item: HTREEITEM) {
        self.loaded.remove(&item.0);
        self.waiting.remove(&item.0);
        for child in children(ui, item) {
            self.forget(ui, child);
        }
    }
}

/// Người dùng bung ra hay thu vào một dòng.
pub fn expanding(info: &NMTREEVIEWW) {
    let item = info.itemNew.hItem;
    let index = info.itemNew.lParam.0 as usize;
    // Lúc app tự dựng cột trái thì `APP` đang được mượn, nên đoạn này không chạy.
    with(|app| {
        let place = app.places.get(index).filter(|place| place.has_more);
        let Some(path) = place.and_then(|place| place.path.clone()) else {
            return;
        };
        if info.action.0 & TVE_EXPAND.0 != 0 {
            app.branches.open.insert(path.clone());
            app.ask_branches(item, path);
        } else {
            app.branches.open.remove(&path);
        }
    });
}

impl App {
    fn ask_branches(&mut self, item: HTREEITEM, path: PathBuf) {
        self.branches.waiting.insert(item.0);
        let (mail, hidden, item) = (self.mail.clone(), self.settings.show_hidden, item.0);
        let _ = thread::Builder::new()
            .name("thu-muc-con".into())
            .spawn(move || {
                let found = branches(&path, hidden);
                mail.send(Event::Branches { item, path, found });
            });
    }

    /// Các thư mục con vừa đọc xong.
    pub fn branched(&mut self, item: isize, path: &Path, found: Found) {
        let ui = self.ui;
        let item = HTREEITEM(item);
        if !self.branches.waiting.remove(&item.0) {
            return;
        }
        let here = self.places.get(index_of(ui, item));
        if here.and_then(|place| place.path.as_deref()) != Some(path) {
            return;
        }
        if self.branches.loaded.get(&item.0) == Some(&found) {
            return;
        }
        for child in children(ui, item) {
            self.branches.forget(ui, child);
            send(ui.places, TVM_DELETEITEM, 0, child.0);
        }
        let info = TVITEMW {
            mask: TVIF_CHILDREN,
            hItem: item,
            cChildren: TVITEMEXW_CHILDREN((!found.is_empty()).into()),
            ..Default::default()
        };
        send(ui.places, TVM_SETITEMW, 0, &raw const info as isize);
        let icon = icons::by_kind("", true);
        for (name, has_more) in &found {
            let folder = path.join(name);
            let place = Place {
                has_more: *has_more,
                ..Place::folder(
                    name.to_string_lossy().into_owned(),
                    folder.clone(),
                    icon,
                    Level::Branch,
                )
            };
            let made = insert(ui, item, self.places.len(), &place);
            self.places.push(place);
            if *has_more && self.branches.open.contains(&folder) {
                self.ask_branches(made, folder);
            }
        }
        self.branches.loaded.insert(item.0, found);
        if self.branches.open.contains(path) {
            send(ui.places, TVM_EXPAND, TVE_EXPAND.0 as usize, item.0);
        }
        self.mark_place();
    }

    /// Bung lại các thư mục đã bung, sau khi dựng lại cột trái. Các cấp sâu hơn bung tiếp khi cấp trên
    /// đọc xong.
    pub fn reopen_branches(&mut self) {
        for (item, index) in items(self.ui) {
            let path = self.places.get(index).filter(|place| place.has_more);
            if let Some(path) = path.and_then(|place| place.path.clone())
                && self.branches.open.contains(&path)
            {
                self.ask_branches(item, path);
            }
        }
    }

    /// Thư mục vừa đọc có thư mục con mới, mất hoặc đổi tên: sửa lại các dòng của nó trong cột trái.
    pub fn follow_branches(&mut self, folder: &Path, entries: &[Entry]) {
        if self.branches.loaded.is_empty() {
            return;
        }
        let hidden = self.settings.show_hidden;
        let now: HashSet<&OsString> = entries
            .iter()
            .filter(|entry| entry.is_dir() && entry.is_shown(hidden))
            .map(|entry| &entry.name)
            .collect();
        let stale: Vec<HTREEITEM> = self
            .branches
            .loaded
            .iter()
            .map(|(item, found)| (HTREEITEM(*item), found))
            .filter(|(item, _)| {
                let place = self.places.get(index_of(self.ui, *item));
                place.and_then(|place| place.path.as_deref()) == Some(folder)
            })
            .filter(|(_, found)| {
                found.len() != now.len() || found.iter().any(|(name, _)| !now.contains(name))
            })
            .map(|(item, _)| item)
            .collect();
        for item in stale {
            self.ask_branches(item, folder.to_owned());
        }
    }
}
