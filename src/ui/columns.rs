//! Các cột của danh sách: cột nào hiện, tên cột, độ rộng, mũi tên sắp xếp.

use std::cell::RefCell;

use windows::{
    Win32::{
        Foundation::HWND,
        UI::Controls::{
            HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMW, HDM_SETITEMW, LVCF_FMT,
            LVCF_SUBITEM, LVCF_TEXT, LVCF_WIDTH, LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW,
            LVM_DELETECOLUMN, LVM_GETCOLUMNWIDTH, LVM_GETHEADER, LVM_INSERTCOLUMNW, LVM_SETCOLUMNW,
        },
    },
    core::{HSTRING, PWSTR},
};

use super::{
    App,
    controls::{Ui, send},
    list,
};
use crate::model::{
    entry::{Column, Sort},
    place,
    settings::Settings,
};

/// Một cột và tên của nó ở nơi đang xem.
pub type Heading = (Column, &'static str);

thread_local! {
    /// Các cột đang hiện, từ trái sang phải. Danh sách hỏi lại ở mọi lần vẽ.
    static SHOWN: RefCell<Vec<Heading>> = const { RefCell::new(Vec::new()) };
}

/// Cột ở một vị trí.
pub fn at(position: i32) -> Column {
    let position = usize::try_from(position).unwrap_or(0);
    SHOWN.with_borrow(|shown| {
        shown
            .get(position)
            .map_or(Column::Name, |(column, _)| *column)
    })
}

pub fn header(ui: Ui) -> HWND {
    HWND(send(ui.list, LVM_GETHEADER, 0, 0) as *mut _)
}

/// Các cột cần hiện ở nơi đang xem.
fn wanted(app: &App) -> Vec<Heading> {
    let plain = |column: Column| (column, column.label());
    let folder = app.folder();
    if place::is_computer(&folder) {
        return vec![
            plain(Column::Name),
            plain(Column::Kind),
            (Column::Size, "Tổng cỡ"),
            plain(Column::Free),
        ];
    }
    if place::is_bin(&folder) {
        return vec![
            plain(Column::Name),
            (Column::Place, "Chỗ cũ"),
            (Column::Modified, "Ngày xóa"),
            plain(Column::Kind),
            plain(Column::Size),
        ];
    }
    let mut columns = vec![plain(Column::Name)];
    if app.view().is_deep() {
        columns.push(plain(Column::Place));
    }
    let chosen = Column::CHOICES.into_iter();
    columns.extend(
        chosen
            .filter(|column| app.settings.shown[*column as usize])
            .map(plain),
    );
    columns
}

/// Ghi lại độ rộng người dùng đã kéo.
pub fn remember(ui: Ui, settings: &mut Settings) {
    let shown = SHOWN.with_borrow(Vec::clone);
    for (index, (column, _)) in shown.iter().enumerate() {
        let width = send(ui.list, LVM_GETCOLUMNWIDTH, index, 0) as i32;
        if width > 0 {
            settings.widths[*column as usize] = ui.unscale(width);
        }
    }
}

impl App {
    /// Đổi các cột cho khớp với nơi đang xem và lựa chọn của người dùng.
    pub fn fit_columns(&mut self) {
        let wanted = wanted(self);
        if SHOWN.with_borrow(|shown| *shown == wanted) {
            return;
        }
        remember(self.ui, &mut self.settings);
        self.fill_columns(wanted);
    }

    /// Dựng lại mọi cột, sau khi độ phân giải màn hình đổi.
    pub fn rebuild_columns(&mut self) {
        self.fill_columns(wanted(self));
    }

    fn fill_columns(&mut self, wanted: Vec<Heading>) {
        let ui = self.ui;
        // Cột đầu không xóa được, chỉ sửa.
        while send(ui.list, LVM_DELETECOLUMN, 1, 0) != 0 {}
        for (index, (column, label)) in wanted.iter().enumerate() {
            let text = HSTRING::from(*label);
            let info = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT | LVCF_SUBITEM,
                fmt: if column.is_number() {
                    LVCFMT_RIGHT
                } else {
                    LVCFMT_LEFT
                },
                cx: ui.scale(self.settings.widths[*column as usize]),
                pszText: PWSTR(text.as_ptr().cast_mut()),
                iSubItem: index as i32,
                ..Default::default()
            };
            let is_there = index == 0 && send(ui.list, LVM_GETCOLUMNWIDTH, 0, 0) > 0;
            let message = if is_there {
                LVM_SETCOLUMNW
            } else {
                LVM_INSERTCOLUMNW
            };
            send(ui.list, message, index, &raw const info as isize);
        }
        SHOWN.set(wanted);
        self.show_sort();
        ui.repaint_list();
    }

    /// Mũi tên ở đầu cột đang sắp xếp.
    pub fn show_sort(&self) {
        let Sort { column, descending } = self.settings.sort;
        let header = header(self.ui);
        let shown = SHOWN.with_borrow(Vec::clone);
        for (index, (this, _)) in shown.iter().enumerate() {
            let mut item = HDITEMW {
                mask: HDI_FORMAT,
                ..Default::default()
            };
            send(header, HDM_GETITEMW, index, &raw mut item as isize);
            item.fmt.0 &= !(HDF_SORTUP.0 | HDF_SORTDOWN.0);
            if *this == column {
                item.fmt.0 |= if descending {
                    HDF_SORTDOWN.0
                } else {
                    HDF_SORTUP.0
                };
            }
            send(header, HDM_SETITEMW, index, &raw const item as isize);
        }
    }

    /// Bật hoặc tắt một cột.
    pub fn toggle_column(&mut self, column: Column) {
        let shown = &mut self.settings.shown[column as usize];
        *shown = !*shown;
        self.fit_columns();
        self.read_details();
    }

    pub fn sort_by(&mut self, column: Column) {
        let sort = &mut self.settings.sort;
        if sort.column == column {
            sort.descending = !sort.descending;
        } else {
            sort.column = column;
            // Ngày và cỡ: bấm lần đầu thì mới nhất, lớn nhất lên trên.
            sort.descending = !matches!(
                column,
                Column::Name | Column::Kind | Column::Place | Column::Author
            );
        }
        self.show_sort();
        list::rearrange(self.ui, &self.view());
        self.read_details();
    }

    pub fn group_by(&mut self, column: Option<Column>) {
        self.settings.group = column;
        if let Some(column) = column
            && self.settings.sort.column != column
        {
            // Chia nhóm theo ngày thì nhóm mới nhất ở trên.
            self.settings.sort = Sort {
                column,
                descending: matches!(column, Column::Modified | Column::Created | Column::Size),
            };
            self.show_sort();
        }
        list::rearrange(self.ui, &self.view());
        self.read_details();
    }
}
