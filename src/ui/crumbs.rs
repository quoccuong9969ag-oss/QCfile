//! Thanh địa chỉ dạng dãy thư mục bấm được. Bấm vào chỗ trống thì thành ô gõ đường dẫn.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        UI::{
            Controls::{
                BTNS_AUTOSIZE, BTNS_NOPREFIX, BTNS_SHOWTEXT, I_IMAGENONE, NMHDR, NMMOUSE,
                TB_ADDBUTTONSW, TB_BUTTONCOUNT, TB_BUTTONSTRUCTSIZE, TB_DELETEBUTTON, TB_GETBUTTON,
                TB_GETITEMRECT, TB_HITTEST, TB_SETBITMAPSIZE, TB_SETBUTTONSIZE, TBBUTTON,
                TBSTATE_ENABLED,
            },
            WindowsAndMessaging::{GetClientRect, PostMessageW, WM_COMMAND},
        },
    },
    core::HSTRING,
};

use super::{
    controls::{Ui, send},
    menus::Command,
    notify::cancel_edit,
    with,
};

/// Mã của nút đầu dãy; các nút sau cộng dần theo cấp thư mục.
const FIRST: usize = 1000;
const DEEPEST: usize = 1000;

thread_local! {
    /// Thư mục đang hiện, để xếp lại khi cửa sổ đổi cỡ.
    static FOLDER: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}

pub fn prepare(bar: HWND) {
    send(bar, TB_BUTTONSTRUCTSIZE, size_of::<TBBUTTON>(), 0);
    send(bar, TB_SETBITMAPSIZE, 0, 0);
}

pub fn show(bar: HWND, folder: &Path) {
    let same = FOLDER.with_borrow(|shown| shown == folder);
    if !same {
        FOLDER.set(folder.to_owned());
        fit(bar);
    }
}

/// Các cấp từ gốc ổ đĩa tới thư mục đang xem.
fn levels(folder: &Path) -> Vec<PathBuf> {
    let mut levels: Vec<PathBuf> = folder.ancestors().map(Path::to_owned).collect();
    levels.reverse();
    levels.truncate(DEEPEST);
    levels
}

/// Đặt lại dãy nút. Không đủ chỗ thì gom các cấp đầu vào nút "…".
pub fn fit(bar: HWND) {
    let levels = levels(&FOLDER.with_borrow(PathBuf::clone));
    let mut area = RECT::default();
    // SAFETY: thanh còn sống; `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(bar, &mut area) };
    send(bar, TB_SETBUTTONSIZE, 0, (area.bottom as isize) << 16);
    for hidden in 0..levels.len() {
        fill(bar, &levels, hidden);
        let count = send(bar, TB_BUTTONCOUNT, 0, 0) as usize;
        let mut last = RECT::default();
        send(
            bar,
            TB_GETITEMRECT,
            count.saturating_sub(1),
            &raw mut last as isize,
        );
        if last.right <= area.right {
            break;
        }
    }
}

fn fill(bar: HWND, levels: &[PathBuf], hidden: usize) {
    while send(bar, TB_DELETEBUTTON, 0, 0) != 0 {}
    for (index, level) in levels.iter().enumerate().skip(hidden.saturating_sub(1)) {
        let mut text = if index < hidden {
            "…".to_owned()
        } else {
            level.file_name().map_or_else(
                || level.to_string_lossy().trim_end_matches('\\').to_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
        };
        if index + 1 < levels.len() {
            text += "  ›";
        }
        let text = HSTRING::from(text);
        let button = TBBUTTON {
            iBitmap: I_IMAGENONE,
            idCommand: (FIRST + index) as i32,
            fsState: TBSTATE_ENABLED as u8,
            fsStyle: (BTNS_AUTOSIZE | BTNS_SHOWTEXT | BTNS_NOPREFIX) as u8,
            iString: text.as_ptr() as isize,
            ..Default::default()
        };
        // Thanh chép chữ lại ngay trong lời gọi.
        send(bar, TB_ADDBUTTONSW, 1, &raw const button as isize);
    }
}

pub fn is_crumb(id: usize) -> bool {
    (FIRST..FIRST + DEEPEST).contains(&id)
}

/// Thư mục của nút ở một điểm trên màn hình.
pub fn folder_at(bar: HWND, at: POINT) -> Option<PathBuf> {
    let mut point = at;
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { ScreenToClient(bar, &mut point) };
    // Số âm là không trúng nút nào.
    let index = send(bar, TB_HITTEST, 0, &raw mut point as isize);
    let mut button = TBBUTTON::default();
    if index < 0 || send(bar, TB_GETBUTTON, index as usize, &raw mut button as isize) == 0 {
        return None;
    }
    let level = usize::try_from(button.idCommand).ok()?.checked_sub(FIRST)?;
    levels(&FOLDER.with_borrow(PathBuf::clone))
        .into_iter()
        .nth(level)
}

/// Bấm một nút trong dãy.
pub fn clicked(ui: Ui, id: usize) {
    cancel_edit(ui);
    let folder = FOLDER.with_borrow(PathBuf::clone);
    if let Some(path) = levels(&folder).into_iter().nth(id - FIRST) {
        with(|app| {
            app.go(path);
            app.ui.focus_list();
        });
    }
}

/// Bấm vào chỗ trống sau dãy nút: chuyển sang ô gõ.
pub fn clicked_blank(ui: Ui, header: &NMHDR, lparam: LPARAM) {
    // SAFETY: NM_CLICK của thanh công cụ luôn đi với NMMOUSE.
    let item = unsafe { (*(lparam.0 as *const NMMOUSE)).dwItemSpec };
    if header.hwndFrom == ui.crumbs && !is_crumb(item) {
        // Đợi thanh xử lý xong cú bấm rồi mới ẩn nó.
        // SAFETY: gửi tới cửa sổ của luồng này.
        let _ = unsafe {
            PostMessageW(
                Some(ui.window),
                WM_COMMAND,
                WPARAM(Command::FocusAddress.id()),
                LPARAM(0),
            )
        };
    }
}
