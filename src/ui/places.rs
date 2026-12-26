//! Cột trái: thư mục đã ghim, thư mục hay dùng, ổ đĩa.

use std::path::{Path, PathBuf};

use windows::{
    Win32::{
        Foundation::POINT,
        Graphics::Gdi::ScreenToClient,
        UI::{
            Controls::{
                HTREEITEM, TVE_EXPAND, TVGN_CARET, TVGN_CHILD, TVGN_DROPHILITE, TVGN_NEXT,
                TVGN_ROOT, TVHITTESTINFO, TVHT_ONITEM, TVHT_ONITEMRIGHT, TVI_LAST, TVI_ROOT,
                TVIF_IMAGE, TVIF_PARAM, TVIF_SELECTEDIMAGE, TVIF_STATE, TVIF_TEXT, TVINSERTSTRUCTW,
                TVINSERTSTRUCTW_0, TVIS_BOLD, TVITEMW, TVM_DELETEITEM, TVM_EXPAND, TVM_GETITEMW,
                TVM_GETNEXTITEM, TVM_HITTEST, TVM_INSERTITEMW, TVM_SELECTITEM, TVM_SETIMAGELIST,
                TVSIL_NORMAL,
            },
            Shell::{
                FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
                FOLDERID_Pictures, FOLDERID_Videos,
            },
            WindowsAndMessaging::{GetCursorPos, WM_SETREDRAW},
        },
    },
    core::{HSTRING, PWSTR},
};

use super::{
    App,
    controls::{Ui, send},
    icons,
};
use crate::{model::format, win::known_folder};

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub label: String,
    /// `None` là dòng tiêu đề của nhóm.
    pub path: Option<PathBuf>,
    pub pinned: bool,
    icon: i32,
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl App {
    fn all_places(&self) -> Vec<Place> {
        let folder = icons::by_kind("", true);
        let title = |label: &str| Place {
            label: label.into(),
            path: None,
            pinned: false,
            icon: folder,
        };
        let mut places = Vec::new();
        if !self.settings.pins.is_empty() {
            places.push(title("Ghim"));
            places.extend(self.settings.pins.iter().map(|path| Place {
                label: name_of(path),
                path: Some(path.clone()),
                pinned: true,
                icon: folder,
            }));
        }
        places.push(title("Thư mục"));
        let common = [
            ("Màn hình nền", &FOLDERID_Desktop),
            ("Tải về", &FOLDERID_Downloads),
            ("Tài liệu", &FOLDERID_Documents),
            ("Ảnh", &FOLDERID_Pictures),
            ("Nhạc", &FOLDERID_Music),
            ("Video", &FOLDERID_Videos),
        ];
        places.extend(common.into_iter().filter_map(|(label, id)| {
            Some(Place {
                label: label.into(),
                path: Some(known_folder(id)?),
                pinned: false,
                icon: folder,
            })
        }));
        if !self.drives.is_empty() {
            places.push(title("Ổ đĩa"));
        }
        for drive in &self.drives {
            let letter = drive.root.to_string_lossy();
            let mut label = letter.trim_end_matches('\\').to_owned();
            if !drive.label.is_empty() {
                label += &format!(" {}", drive.label);
            }
            if let Some(free) = drive.free {
                label += &format!(" (trống {})", format::size(free));
            }
            places.push(Place {
                label,
                path: Some(drive.root.clone()),
                pinned: false,
                icon: icons::drive(&letter),
            });
        }
        places
    }

    /// Dựng lại cột trái, chỉ khi có gì đổi.
    pub fn show_places(&mut self) {
        let places = self.all_places();
        if places != self.places {
            self.places = places;
            fill(self.ui, &self.places);
        }
        self.mark_place();
    }

    /// Đánh dấu chỗ đang xem.
    pub fn mark_place(&self) {
        let current = self.folder();
        let index = self
            .places
            .iter()
            .position(|place| place.path.as_ref() == Some(&current));
        let item = index.and_then(|index| {
            items(self.ui)
                .into_iter()
                .find(|(_, found)| *found == index)
                .map(|(item, _)| item)
        });
        send(
            self.ui.places,
            TVM_SELECTITEM,
            TVGN_CARET as usize,
            item.unwrap_or_default().0,
        );
    }
}

fn next(ui: Ui, how: u32, from: HTREEITEM) -> HTREEITEM {
    HTREEITEM(send(ui.places, TVM_GETNEXTITEM, how as usize, from.0))
}

/// Mọi dòng con và số thứ tự của nó trong `places`.
fn items(ui: Ui) -> Vec<(HTREEITEM, usize)> {
    let mut found = Vec::new();
    let mut group = next(ui, TVGN_ROOT, HTREEITEM::default());
    while group.0 != 0 {
        let mut item = next(ui, TVGN_CHILD, group);
        while item.0 != 0 {
            found.push((item, index_of(ui, item)));
            item = next(ui, TVGN_NEXT, item);
        }
        group = next(ui, TVGN_NEXT, group);
    }
    found
}

fn index_of(ui: Ui, item: HTREEITEM) -> usize {
    let mut info = TVITEMW {
        mask: TVIF_PARAM,
        hItem: item,
        ..Default::default()
    };
    send(ui.places, TVM_GETITEMW, 0, &raw mut info as isize);
    info.lParam.0 as usize
}

fn fill(ui: Ui, places: &[Place]) {
    send(ui.places, WM_SETREDRAW, 0, 0);
    send(
        ui.places,
        TVM_SETIMAGELIST,
        TVSIL_NORMAL as usize,
        icons::system_list().0,
    );
    send(ui.places, TVM_DELETEITEM, 0, TVI_ROOT.0);
    let mut group = TVI_ROOT;
    let mut groups = Vec::new();
    for (index, place) in places.iter().enumerate() {
        let text = HSTRING::from(&place.label);
        let is_title = place.path.is_none();
        let item = TVITEMW {
            mask: TVIF_TEXT | TVIF_PARAM | TVIF_IMAGE | TVIF_SELECTEDIMAGE | TVIF_STATE,
            pszText: PWSTR(text.as_ptr().cast_mut()),
            lParam: windows::Win32::Foundation::LPARAM(index as isize),
            iImage: place.icon,
            iSelectedImage: place.icon,
            state: if is_title {
                TVIS_BOLD
            } else {
                Default::default()
            },
            stateMask: TVIS_BOLD,
            ..Default::default()
        };
        let insert = TVINSERTSTRUCTW {
            hParent: if is_title { TVI_ROOT } else { group },
            hInsertAfter: TVI_LAST,
            Anonymous: TVINSERTSTRUCTW_0 { item },
        };
        let made = HTREEITEM(send(
            ui.places,
            TVM_INSERTITEMW,
            0,
            &raw const insert as isize,
        ));
        if is_title {
            group = made;
            groups.push(made);
        }
    }
    for group in groups {
        send(ui.places, TVM_EXPAND, TVE_EXPAND.0 as usize, group.0);
    }
    send(ui.places, WM_SETREDRAW, 1, 0);
}

/// Dòng đang được chọn bằng bàn phím.
pub fn chosen(ui: Ui) -> usize {
    let item = next(ui, TVGN_CARET, HTREEITEM::default());
    if item.0 == 0 {
        usize::MAX
    } else {
        index_of(ui, item)
    }
}

/// Dòng dưới con trỏ chuột.
pub fn under_mouse(ui: Ui) -> usize {
    let mut point = POINT::default();
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { GetCursorPos(&mut point) };
    row_at(ui, point).map_or(usize::MAX, |(_, index)| index)
}

/// Làm sáng dòng sẽ nhận file đang kéo.
pub fn mark_drop(ui: Ui, item: Option<HTREEITEM>) {
    send(
        ui.places,
        TVM_SELECTITEM,
        TVGN_DROPHILITE as usize,
        item.unwrap_or_default().0,
    );
}

/// Dòng ở một điểm trên màn hình, và số thứ tự của nó trong `places`.
pub fn row_at(ui: Ui, at: POINT) -> Option<(HTREEITEM, usize)> {
    let mut point = at;
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { ScreenToClient(ui.places, &mut point) };
    let mut info = TVHITTESTINFO {
        pt: point,
        ..Default::default()
    };
    send(ui.places, TVM_HITTEST, 0, &raw mut info as isize);
    let on_item = info.flags.0 & (TVHT_ONITEM.0 | TVHT_ONITEMRIGHT.0) != 0;
    (on_item && info.hItem.0 != 0).then(|| (info.hItem, index_of(ui, info.hItem)))
}
