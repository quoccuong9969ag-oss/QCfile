//! Tin từ các control: danh sách, tab, cột trái; đổi tên tại chỗ.

use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Controls::{
            LVIF_STATE, LVM_CANCELEDITLABEL, LVM_GETEDITCONTROL, LVN_BEGINDRAG,
            LVN_BEGINLABELEDITW, LVN_BEGINRDRAG, LVN_COLUMNCLICK, LVN_ENDLABELEDITW,
            LVN_GETDISPINFOW, LVN_ITEMCHANGED, LVN_ODFINDITEMW, LVN_ODSTATECHANGED, NM_CLICK,
            NM_CUSTOMDRAW, NM_DBLCLK, NM_RCLICK, NM_RETURN, NMHDR, NMLISTVIEW, NMLVDISPINFOW,
            NMLVFINDITEMW, NMTREEVIEWW, TCHITTESTINFO, TCM_GETCURSEL, TCM_HITTEST, TCN_SELCHANGE,
            TVN_ITEMEXPANDINGW,
        },
        WindowsAndMessaging::{GetCursorPos, PostMessageW},
    },
};

use super::actions::{run, ui};
use super::{
    WM_RENAME, WM_SELECT_STEM, branches, columns,
    controls::{ID_CRUMBS, ID_LIST, ID_PLACES, ID_TABS, Ui, send},
    crumbs, dialogs, drag, headings, list,
    menus::{self, Command},
    places, theme, with,
};
use crate::{model::names, ops::Job};

/// Đổi tên sau khi ô gõ tên đã đóng hẳn.
pub fn finish_rename() {
    let Some((ui, Some((target, name)))) = with(|app| (app.ui, app.renaming.take())) else {
        return;
    };
    let old = target
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let old = old.unwrap_or_default();
    if name == old {
        return;
    }
    if let Some(problem) = names::problem(&name) {
        dialogs::info(ui.window, "Không đặt được tên này", problem);
        return;
    }
    let (before, after) = (
        names::split(&old, target.is_dir).1,
        names::split(&name, target.is_dir).1,
    );
    if !before.eq_ignore_ascii_case(after) {
        let title = format!("Đổi đuôi file từ “{before}” thành “{after}”?");
        let text = "Đuôi file cho Windows biết mở bằng app nào. Đổi đuôi không làm đổi nội dung, nhưng \
                    file có thể không mở được nữa.";
        if !dialogs::confirm(ui.window, &title, text, "Đổi đuôi", "Không") {
            return;
        }
    }
    with(|app| app.submit(Job::Rename(target, name), 0));
}

pub fn begin_edit(row: usize, window: HWND) -> bool {
    let Some((target, _)) = list::at(row) else {
        return false;
    };
    if target.path.to_str().is_none_or(names::is_misread) {
        with(|app| app.say("Windows đọc sai tên này nên không đổi tên được ở đây."));
        return false;
    }
    let allowed = with(|app| {
        let ready = app.folder() == list::folder();
        if ready {
            app.editing = Some(target);
        }
        ready
    });
    if allowed == Some(true) {
        // SAFETY: gửi tới cửa sổ của luồng này.
        let _ = unsafe { PostMessageW(Some(window), WM_SELECT_STEM, WPARAM(row), LPARAM(0)) };
        return true;
    }
    false
}

/// Bỏ ô đang gõ tên trước khi làm việc khác. Phải gọi khi không mượn `APP`, vì danh sách báo lại
/// ngay là ô đã đóng.
pub fn cancel_edit(ui: Ui) {
    if send(ui.list, LVM_GETEDITCONTROL, 0, 0) != 0 {
        send(ui.list, LVM_CANCELEDITLABEL, 0, 0);
    }
}

pub fn tab_under_mouse(ui: Ui) -> usize {
    let mut point = POINT::default();
    // SAFETY: `point` là biến cục bộ.
    let _ = unsafe { GetCursorPos(&mut point) };
    tab_at(ui, point)
}

/// Tab ở một điểm trên màn hình; `usize::MAX` là không có.
pub fn tab_at(ui: Ui, at: POINT) -> usize {
    let mut info = TCHITTESTINFO {
        pt: at,
        ..Default::default()
    };
    // SAFETY: `info` là biến cục bộ.
    let _ = unsafe { ScreenToClient(ui.tabs, &mut info.pt) };
    send(ui.tabs, TCM_HITTEST, 0, &raw mut info as isize) as usize
}

pub fn close_tab_under_mouse() {
    if let Some(ui) = ui() {
        let index = tab_under_mouse(ui);
        with(|app| app.close_tab(index));
    }
}

/// WM_NOTIFY. `None` là để Windows xử lý.
pub fn notify(header: &NMHDR, lparam: LPARAM) -> Option<isize> {
    let code = header.code;
    if matches!(header.idFrom, ID_TABS | ID_PLACES)
        && matches!(code, TCN_SELCHANGE | NM_CLICK | NM_RETURN | NM_RCLICK)
    {
        cancel_edit(ui()?);
    }
    match header.idFrom {
        ID_LIST => match code {
            LVN_GETDISPINFOW => {
                // SAFETY: LVN_GETDISPINFOW luôn đi với NMLVDISPINFOW.
                list::fill(unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) });
            }
            LVN_ODFINDITEMW => {
                // SAFETY: LVN_ODFINDITEMW luôn đi với NMLVFINDITEMW.
                return Some(list::find(unsafe { &*(lparam.0 as *const NMLVFINDITEMW) }));
            }
            LVN_ITEMCHANGED => {
                // SAFETY: LVN_ITEMCHANGED luôn đi với NMLISTVIEW.
                let info = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
                if info.uChanged.contains(LVIF_STATE) {
                    list::selection_changed(parent(header));
                }
            }
            LVN_ODSTATECHANGED => list::selection_changed(parent(header)),
            LVN_COLUMNCLICK => {
                // SAFETY: LVN_COLUMNCLICK luôn đi với NMLISTVIEW.
                let info = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
                let column = columns::at(info.iSubItem);
                with(|app| app.sort_by(column));
            }
            NM_DBLCLK => run(Command::Open),
            NM_CUSTOMDRAW => return headings::draw(ui()?, lparam),
            LVN_BEGINDRAG | LVN_BEGINRDRAG => drag::begin(ui()?),
            LVN_BEGINLABELEDITW => {
                // SAFETY: LVN_BEGINLABELEDITW luôn đi với NMLVDISPINFOW.
                let row = unsafe { (*(lparam.0 as *const NMLVDISPINFOW)).item.iItem };
                let allowed = begin_edit(row as usize, parent(header));
                return Some(isize::from(!allowed));
            }
            LVN_ENDLABELEDITW => {
                // SAFETY: LVN_ENDLABELEDITW luôn đi với NMLVDISPINFOW; chuỗi kết thúc bằng 0.
                let text = unsafe {
                    let item = &(*(lparam.0 as *const NMLVDISPINFOW)).item;
                    (!item.pszText.is_null())
                        .then(|| item.pszText.to_string().ok())
                        .flatten()
                };
                end_edit(text, parent(header));
            }
            _ => return None,
        },
        ID_TABS => match code {
            TCN_SELCHANGE => {
                with(|app| {
                    let index = send(app.ui.tabs, TCM_GETCURSEL, 0, 0) as usize;
                    if index == app.tabs.len() {
                        app.active = index - 1;
                        app.new_tab(app.folder());
                    } else {
                        app.switch_tab(index);
                    }
                    app.ui.focus_list();
                });
            }
            NM_RCLICK => {
                let ui = ui()?;
                let index = tab_under_mouse(ui);
                let is_tab = with(|app| index < app.tabs.len()) == Some(true);
                if is_tab && menus::asks_to_close(ui.window) {
                    with(|app| app.close_tab(index));
                }
            }
            _ => return None,
        },
        ID_CRUMBS if code == NM_CUSTOMDRAW => return theme::draw_crumbs(header, lparam),
        ID_CRUMBS if code == NM_CLICK => crumbs::clicked_blank(ui()?, header, lparam),
        ID_PLACES => match code {
            TVN_ITEMEXPANDINGW => {
                // SAFETY: TVN_ITEMEXPANDINGW luôn đi với NMTREEVIEWW.
                branches::expanding(unsafe { &*(lparam.0 as *const NMTREEVIEWW) });
            }
            NM_CLICK | NM_RETURN => {
                let ui = ui()?;
                let index = if code == NM_CLICK {
                    places::under_mouse(ui)
                } else {
                    places::chosen(ui)
                };
                with(|app| {
                    let path = app.places.get(index).and_then(|place| place.path.clone());
                    if let Some(path) = path.filter(|path| *path != app.folder()) {
                        app.go(path);
                    }
                });
                return Some(isize::from(code == NM_RETURN));
            }
            _ => return None,
        },
        _ => return theme::draw_button(header, lparam),
    }
    Some(0)
}

pub fn parent(header: &NMHDR) -> HWND {
    use windows::Win32::UI::WindowsAndMessaging::GetParent;
    // SAFETY: control đang gửi thông điệp nên còn sống.
    unsafe { GetParent(header.hwndFrom) }.unwrap_or_default()
}

pub fn end_edit(text: Option<String>, window: HWND) {
    with(|app| {
        let target = app.editing.take();
        app.renaming = target.zip(text);
        if app.stale {
            app.load();
        }
    });
    // SAFETY: gửi tới cửa sổ của luồng này.
    let _ = unsafe { PostMessageW(Some(window), WM_RENAME, WPARAM(0), LPARAM(0)) };
}
