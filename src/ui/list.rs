//! Danh sách file: ListView ảo, chỉ giữ dữ liệu một chỗ và vẽ khi cần.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Controls::{
            EM_SETSEL, LIST_VIEW_ITEM_STATE_FLAGS, LVHITTESTINFO, LVIF_IMAGE, LVIF_STATE,
            LVIF_TEXT, LVIS_CUT, LVIS_DROPHILITED, LVIS_FOCUSED, LVIS_OVERLAYMASK, LVIS_SELECTED,
            LVITEMW, LVM_EDITLABELW, LVM_ENSUREVISIBLE, LVM_GETEDITCONTROL, LVM_GETNEXTITEM,
            LVM_HITTEST, LVM_REDRAWITEMS, LVM_SETITEMCOUNT, LVM_SETITEMSTATE, LVNI_FOCUSED,
            LVNI_SELECTED, NMLVDISPINFOW, NMLVFINDITEMW,
        },
        WindowsAndMessaging::{PostMessageW, WM_SETREDRAW},
    },
};

use super::{
    WM_SELECTION,
    controls::{PLACE, Ui, field_at, send},
    icons,
};
use crate::{
    model::{
        entry::{Entry, Sort, arrange},
        format, names,
        text::fold,
    },
    ops::Target,
    win::date,
};

/// Các trạng thái mà ListView phải hỏi lại, thay vì tự nhớ.
pub const CALLBACK_STATES: u32 = LVIS_CUT.0 | LVIS_OVERLAYMASK.0 | LVIS_DROPHILITED.0;

const BOTH: LIST_VIEW_ITEM_STATE_FLAGS =
    LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);

impl View {
    /// Có tìm trong thư mục con không. Một chữ thì ra quá nhiều, nên chỉ lọc tại chỗ.
    pub fn is_deep(&self) -> bool {
        self.filter.trim().chars().count() >= 2
    }
}

pub struct View {
    pub filter: String,
    pub show_hidden: bool,
    pub sort: Sort,
}

#[derive(Default)]
struct Model {
    folder: PathBuf,
    /// Mục ngay trong thư mục, rồi tới kết quả tìm trong thư mục con từ vị trí `top` trở đi.
    entries: Vec<Entry>,
    top: usize,
    /// Dòng đang hiện, là số thứ tự trong `entries`.
    rows: Vec<u32>,
    by_kind: HashMap<String, i32>,
    own: HashMap<OsString, Option<i32>>,
    ask_icon: Option<Sender<PathBuf>>,
    link: u32,
}

impl Model {
    fn at(&self, row: usize) -> Option<&Entry> {
        self.entries.get(*self.rows.get(row)? as usize)
    }

    fn icon(&mut self, row: usize) -> i32 {
        let Some(entry) = self.at(row) else {
            return 0;
        };
        let (is_dir, extension) = (entry.is_dir(), entry.extension());
        // Biểu tượng riêng cần đọc file, nên không hỏi với file còn trên đám mây.
        if !is_dir && icons::has_own_icon(&extension) && !entry.is_cloud() {
            let name = entry.name.clone();
            match self.own.get(&name) {
                Some(Some(icon)) => return *icon,
                Some(None) => {}
                None => {
                    if let Some(ask) = &self.ask_icon {
                        let _ = ask.send(self.folder.join(&name));
                    }
                    self.own.insert(name, None);
                }
            }
        }
        let kind = if is_dir { "/".to_owned() } else { extension };
        *self
            .by_kind
            .entry(kind)
            .or_insert_with_key(|kind| icons::by_kind(kind.trim_matches('/'), is_dir))
    }
}

thread_local! {
    // Tách khỏi `APP`: ListView hỏi chữ và biểu tượng cả khi `APP` đang được mượn.
    // Không gửi thông điệp nào tới ListView trong lúc đang mượn `LIST`.
    static LIST: RefCell<Model> = RefCell::new(Model::default());
    static SELECTION_SENT: Cell<bool> = const { Cell::new(false) };
    /// Dòng sáng lên vì đang kéo file ngang qua.
    static DROP: Cell<Option<usize>> = const { Cell::new(None) };
}

fn read<T>(action: impl FnOnce(&Model) -> T) -> T {
    LIST.with_borrow(action)
}

pub fn start(ask_icon: Sender<PathBuf>) {
    LIST.with_borrow_mut(|list| {
        list.ask_icon = Some(ask_icon);
        list.link = icons::link_overlay() << 8;
    });
}

pub fn folder() -> PathBuf {
    read(|list| list.folder.clone())
}

fn selected_rows(ui: Ui) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut row = -1isize;
    loop {
        row = send(
            ui.list,
            LVM_GETNEXTITEM,
            row as usize,
            LVNI_SELECTED as isize,
        );
        let Ok(found) = usize::try_from(row) else {
            return rows;
        };
        rows.push(found);
    }
}

fn focused_row(ui: Ui) -> Option<usize> {
    usize::try_from(send(
        ui.list,
        LVM_GETNEXTITEM,
        usize::MAX,
        LVNI_FOCUSED as isize,
    ))
    .ok()
}

/// Các mục đang chọn, chốt lại ngay lúc hỏi.
pub fn selected(ui: Ui) -> Vec<(Target, Entry)> {
    let rows = selected_rows(ui);
    read(|list| rows.iter().filter_map(|row| pick(list, *row)).collect())
}

fn pick(list: &Model, row: usize) -> Option<(Target, Entry)> {
    let entry = list.at(row)?;
    let target = Target {
        path: list.folder.join(&entry.name),
        is_dir: entry.is_dir(),
        size: entry.size,
        created: entry.created,
        modified: entry.modified,
    };
    Some((target, entry.clone()))
}

pub fn at(row: usize) -> Option<(Target, Entry)> {
    read(|list| pick(list, row))
}

/// Số dòng, số dòng đang chọn, số file trong đó và tổng cỡ.
pub fn totals(ui: Ui) -> (usize, usize, usize, u64) {
    let rows = selected_rows(ui);
    read(|list| {
        let files = rows
            .iter()
            .filter_map(|row| list.at(*row))
            .filter(|entry| !entry.is_dir());
        let (count, bytes) = files.fold((0, 0), |(count, bytes), entry| {
            (count + 1, bytes + entry.size)
        });
        (list.rows.len(), rows.len(), count, bytes)
    })
}

/// Thay dữ liệu. Cùng thư mục thì giữ các mục đang chọn theo tên, vì số dòng đã đổi.
/// `select` khác rỗng thì chọn các tên đó thay vào.
pub fn show(ui: Ui, folder: &Path, entries: Vec<Entry>, view: &View, select: &[OsString]) {
    let same = read(|list| list.folder == folder);
    let keep = names_of(ui);
    LIST.with_borrow_mut(|list| {
        let mut entries = entries;
        let top = entries.len();
        if !same {
            list.own.clear();
        } else if view.is_deep() {
            // Kết quả trong thư mục con còn dùng được tới khi tìm lại xong.
            entries.extend(list.entries.drain(list.top..));
        }
        list.top = top;
        list.rows = arrange(&entries, &view.filter, view.show_hidden, view.sort);
        list.folder = folder.to_owned();
        list.entries = entries;
    });
    let chosen: HashSet<OsString> = select.iter().cloned().collect();
    match (chosen.is_empty(), same) {
        (false, _) => apply(ui, &chosen, select.first(), true),
        (true, true) => apply(ui, &keep.0, keep.1.as_ref(), false),
        (true, false) => apply(ui, &chosen, None, true),
    }
}

/// Thay hoặc thêm kết quả tìm trong thư mục con, giữ các mục đang chọn.
pub fn show_found(ui: Ui, found: Vec<Entry>, add: bool, view: &View, select: &[OsString]) {
    let keep = names_of(ui);
    LIST.with_borrow_mut(|list| {
        if !add {
            list.entries.truncate(list.top);
        }
        list.entries.extend(found);
        list.rows = arrange(&list.entries, &view.filter, view.show_hidden, view.sort);
    });
    if select.is_empty() {
        apply(ui, &keep.0, keep.1.as_ref(), false);
    } else {
        apply(ui, &select.iter().cloned().collect(), select.first(), true);
    }
}

/// Sắp xếp hoặc lọc lại. Dòng bị lọc mất thì không còn được chọn, để lệnh xóa không trúng thứ
/// người dùng không nhìn thấy.
pub fn rearrange(ui: Ui, view: &View) {
    let keep = names_of(ui);
    LIST.with_borrow_mut(|list| {
        if !view.is_deep() {
            list.entries.truncate(list.top);
        }
        list.rows = arrange(&list.entries, &view.filter, view.show_hidden, view.sort);
    });
    apply(ui, &keep.0, keep.1.as_ref(), true);
}

fn names_of(ui: Ui) -> (HashSet<OsString>, Option<OsString>) {
    let (rows, focused) = (selected_rows(ui), focused_row(ui));
    read(|list| {
        let name = |row: usize| list.at(row).map(|entry| entry.name.clone());
        (
            rows.into_iter().filter_map(name).collect(),
            focused.and_then(name),
        )
    })
}

fn set_state(ui: Ui, row: usize, state: LIST_VIEW_ITEM_STATE_FLAGS) {
    let item = LVITEMW {
        state,
        stateMask: BOTH,
        ..Default::default()
    };
    send(ui.list, LVM_SETITEMSTATE, row, &raw const item as isize);
}

fn apply(ui: Ui, chosen: &HashSet<OsString>, focus: Option<&OsString>, scroll: bool) {
    const LVSICF_NOSCROLL: isize = 2;
    let (count, marks, focused) = read(|list| {
        let mut marks = Vec::new();
        let mut focused = None;
        if !chosen.is_empty() || focus.is_some() {
            for (row, index) in list.rows.iter().enumerate() {
                let name = &list.entries[*index as usize].name;
                if chosen.contains(name) {
                    marks.push(row);
                }
                if focus == Some(name) {
                    focused = Some(row);
                }
            }
        }
        (list.rows.len(), marks, focused)
    });
    let old_focus = focused_row(ui);
    send(ui.list, WM_SETREDRAW, 0, 0);
    set_state(ui, usize::MAX, LIST_VIEW_ITEM_STATE_FLAGS(0));
    send(ui.list, LVM_SETITEMCOUNT, count, LVSICF_NOSCROLL);
    for row in &marks {
        set_state(ui, *row, LVIS_SELECTED);
    }
    if count > 0 {
        // Mục đang đứng đã mất (vừa xóa) thì đứng ở dòng cùng chỗ, nhưng không chọn nó.
        let nearby = old_focus.filter(|_| !scroll).unwrap_or(0).min(count - 1);
        let row = focused.or(marks.first().copied()).unwrap_or(nearby);
        let state = if marks.contains(&row) {
            BOTH
        } else {
            LVIS_FOCUSED
        };
        set_state(ui, row, state);
        if scroll {
            send(ui.list, LVM_ENSUREVISIBLE, row, 0);
        }
    }
    send(ui.list, WM_SETREDRAW, 1, 0);
    ui.repaint_list();
    selection_changed(ui.window);
}

pub fn select_all(ui: Ui) {
    set_state_kept(ui, usize::MAX, LVIS_SELECTED);
}

fn set_state_kept(ui: Ui, row: usize, state: LIST_VIEW_ITEM_STATE_FLAGS) {
    let item = LVITEMW {
        state,
        stateMask: state,
        ..Default::default()
    };
    send(ui.list, LVM_SETITEMSTATE, row, &raw const item as isize);
}

/// Đứng ở dòng đầu và chọn nó, khi bấm Enter trong ô lọc.
pub fn select_first(ui: Ui) {
    set_state(ui, usize::MAX, LIST_VIEW_ITEM_STATE_FLAGS(0));
    if read(|list| !list.rows.is_empty()) {
        set_state(ui, 0, BOTH);
    }
}

/// Chọn một dòng rồi mở ô đổi tên.
pub fn edit_focused(ui: Ui) {
    let rows = selected_rows(ui);
    if let [row] = rows[..] {
        send(ui.list, LVM_EDITLABELW, row, 0);
    }
}

pub fn select_stem(ui: Ui, row: usize) {
    let edit = HWND(send(ui.list, LVM_GETEDITCONTROL, 0, 0) as *mut _);
    let Some((_, entry)) = at(row).filter(|_| !edit.is_invalid()) else {
        return;
    };
    let name = entry.title();
    let stem = names::split(&name, entry.is_dir()).0.encode_utf16().count();
    send(edit, EM_SETSEL, 0, stem as isize);
}

pub fn set_icon(ui: Ui, path: &Path, icon: i32) {
    let row = LIST.with_borrow_mut(|list| {
        let name = path.strip_prefix(&list.folder).ok()?.as_os_str().to_owned();
        let row = (0..list.rows.len()).find(|row| list.at(*row).is_some_and(|e| e.name == name));
        list.own.insert(name, Some(icon));
        row
    });
    if let Some(row) = row {
        send(ui.list, LVM_REDRAWITEMS, row, row as isize);
    }
}

/// Dòng ở một điểm trên màn hình.
pub fn row_at(ui: Ui, at: POINT) -> Option<usize> {
    let mut info = LVHITTESTINFO {
        pt: at,
        ..Default::default()
    };
    // SAFETY: `info` là biến cục bộ.
    let _ = unsafe { ScreenToClient(ui.list, &mut info.pt) };
    usize::try_from(send(ui.list, LVM_HITTEST, 0, &raw mut info as isize)).ok()
}

/// Làm sáng dòng sẽ nhận file đang kéo.
pub fn mark_drop(ui: Ui, row: Option<usize>) {
    let old = DROP.replace(row);
    if old != row {
        for row in [old, row].into_iter().flatten() {
            send(ui.list, LVM_REDRAWITEMS, row, row as isize);
        }
    }
}

pub fn selection_changed(window: HWND) {
    if !SELECTION_SENT.replace(true) {
        // SAFETY: gửi tới cửa sổ của chính luồng này.
        let _ = unsafe { PostMessageW(Some(window), WM_SELECTION, WPARAM(0), LPARAM(0)) };
    }
}
pub fn selection_seen() {
    SELECTION_SENT.set(false);
}

/// ListView hỏi nội dung một ô.
pub fn fill(info: &mut NMLVDISPINFOW) {
    let field = field_at(info.hdr.hwndFrom, info.item.iSubItem);
    let item = &mut info.item;
    let Ok(row) = usize::try_from(item.iItem) else {
        return;
    };
    LIST.with(|list| {
        let Ok(mut list) = list.try_borrow_mut() else {
            return;
        };
        if item.mask.contains(LVIF_IMAGE) {
            item.iImage = list.icon(row);
        }
        let link = list.link;
        let Some(entry) = list.at(row) else {
            return;
        };
        if item.mask.contains(LVIF_STATE) {
            item.state = LIST_VIEW_ITEM_STATE_FLAGS(
                if entry.is_hidden() { LVIS_CUT.0 } else { 0 }
                    | if entry.is_link() || entry.extension() == "lnk" {
                        link
                    } else {
                        0
                    }
                    | if DROP.get() == Some(row) {
                        LVIS_DROPHILITED.0
                    } else {
                        0
                    },
            );
        }
        if item.mask.contains(LVIF_TEXT) && item.cchTextMax > 0 && !item.pszText.is_null() {
            let text = match field {
                0 => entry.title(),
                PLACE => entry.place(),
                1 => date(entry.modified),
                2 if entry.is_cloud() => format!("{} (trên mạng)", entry.kind()),
                2 => entry.kind(),
                _ if entry.is_dir() => String::new(),
                _ => format::size(entry.size),
            };
            let room = item.cchTextMax as usize - 1;
            let units: Vec<u16> = text.encode_utf16().take(room).chain([0]).collect();
            // SAFETY: ListView đưa vùng nhớ `cchTextMax` ký tự; `units` không dài hơn.
            unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), item.pszText.0, units.len()) };
        }
    });
}

/// Gõ vài chữ đầu để nhảy tới mục, không cần dấu. -1 là không có.
pub fn find(info: &NMLVFINDITEMW) -> isize {
    if info.lvfi.psz.is_null() {
        return -1;
    }
    // SAFETY: ListView đưa chuỗi kết thúc bằng 0, sống tới hết thông điệp.
    let typed = fold(&unsafe { info.lvfi.psz.to_string() }.unwrap_or_default());
    read(|list| {
        let count = list.rows.len();
        let start = usize::try_from(info.iStart).unwrap_or(0);
        (0..count)
            .map(|step| (start + step) % count)
            .find(|row| {
                list.at(*row)
                    .is_some_and(|entry| entry.key.starts_with(&typed))
            })
            .map_or(-1, |row| row as isize)
    })
}
