//! Cửa sổ đổi tên nhiều mục cùng lúc, thấy trước mọi tên mới rồi mới đổi.

use std::{cell::RefCell, collections::HashSet};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{COLOR_BTNFACE, HBRUSH},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT, LVM_INSERTCOLUMNW, LVM_REDRAWITEMS,
                LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMCOUNT,
                LVN_GETDISPINFOW, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_NOSORTHEADER,
                LVS_OWNERDATA, LVS_REPORT, NMHDR, NMLVDISPINFOW, WC_BUTTONW, WC_COMBOBOXW,
                WC_EDITW, WC_LISTVIEWW, WC_STATICW,
            },
            Input::KeyboardAndMouse::{EnableWindow, SetFocus},
            WindowsAndMessaging::{
                BS_DEFPUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE,
                CBS_DROPDOWNLIST, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                EN_CHANGE, ES_AUTOHSCROLL, GetClientRect, GetMessageW, GetWindowRect, HMENU,
                IDC_ARROW, IDCANCEL, IDOK, IsDialogMessageW, IsWindow, LoadCursorW, MINMAXINFO,
                MSG, MoveWindow, PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOW,
                SetForegroundWindow, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
                WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
                WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_NOTIFY, WM_SETFONT, WM_SIZE,
                WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE,
                WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_THICKFRAME, WS_VISIBLE,
                WS_VSCROLL,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

use super::{
    controls::{Ui, send, set_text, text_of},
    list, theme, with,
};
use crate::{
    model::batch::{Change, Way, common_start, plan},
    ops::{Job, Target},
};

const CLASS: PCWSTR = w!("QCfileBatch");
const ID_WAY: usize = 10;
const ID_FIRST: usize = 11;
const ID_SECOND: usize = 12;

struct Batch {
    ui: Ui,
    window: HWND,
    way: HWND,
    labels: [HWND; 2],
    inputs: [HWND; 2],
    list: HWND,
    note: HWND,
    yes: HWND,
    no: HWND,
    items: Vec<(String, bool)>,
    others: HashSet<String>,
    changes: Vec<Change>,
    /// Chữ đang đưa cho danh sách; phải sống tới lần hỏi sau.
    text: Vec<u16>,
    is_agreed: bool,
}

thread_local! {
    // Không gửi tin nào tới cửa sổ trong lúc đang mượn.
    static BATCH: RefCell<Option<Batch>> = const { RefCell::new(None) };
}

fn batch<T>(action: impl FnOnce(&mut Batch) -> T) -> Option<T> {
    BATCH.with(|batch| batch.try_borrow_mut().ok()?.as_mut().map(action))
}

/// Hỏi cách đổi tên, rồi xếp việc nếu người dùng đồng ý.
pub fn open(ui: Ui, targets: &[Target]) {
    let items: Vec<(String, bool)> = targets
        .iter()
        .map(|target| {
            let name = target.path.file_name().unwrap_or_default();
            (name.to_string_lossy().into_owned(), target.is_dir)
        })
        .collect();
    let mut others = list::names_here();
    for (name, _) in &items {
        others.remove(&name.to_lowercase());
    }
    if !create(ui, items, others) {
        return;
    }
    update();
    run(ui);
    let Some(done) = BATCH.take() else {
        return;
    };
    if done.is_agreed {
        let changes: Vec<(Target, String)> = targets
            .iter()
            .cloned()
            .zip(done.changes)
            .zip(done.items)
            .filter(|((_, change), (old, _))| change.name != *old && change.problem.is_none())
            .map(|((target, change), _)| (target, change.name))
            .collect();
        if !changes.is_empty() {
            with(|app| app.submit(Job::RenameMany(changes), 0));
        }
    }
    with(|app| app.ui.focus_list());
}

/// Tạo cửa sổ và các ô bên trong.
fn create(ui: Ui, items: Vec<(String, bool)>, others: HashSet<String>) -> bool {
    let mut around = RECT::default();
    let (wide, high) = (ui.scale(720), ui.scale(520));
    let title = HSTRING::from(format!("Đổi tên {} mục", items.len()));
    // SAFETY: con trỏ là chuỗi tĩnh hoặc biến cục bộ sống tới hết lời gọi. Đăng ký lớp lần thứ hai chỉ
    // báo lỗi, lớp cũ vẫn dùng được.
    let window = unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default().into();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let _ = GetWindowRect(ui.window, &mut around);
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            CLASS,
            &title,
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN,
            around.left + (around.right - around.left - wide) / 2,
            around.top + (around.bottom - around.top - high) / 2,
            wide,
            high,
            Some(ui.window),
            None,
            Some(instance),
            None,
        )
    };
    let Ok(window) = window else {
        return false;
    };
    let make = |class: PCWSTR, text: &str, style: WINDOW_STYLE, id: usize| {
        let edge = if class == WC_EDITW || class == WC_LISTVIEWW {
            WS_EX_CLIENTEDGE
        } else {
            WINDOW_EX_STYLE::default()
        };
        // SAFETY: `window` vừa tạo; chuỗi sống tới hết lời gọi.
        let control = unsafe {
            CreateWindowExW(
                edge,
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as *mut _)),
                None,
                None,
            )
        }
        .unwrap_or_default();
        send(control, WM_SETFONT, ui.font().0 as usize, 1);
        control
    };
    let plain = WINDOW_STYLE::default();
    let typed = WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    let dropped = WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32);
    let rows = WS_TABSTOP | WINDOW_STYLE(LVS_REPORT | LVS_OWNERDATA | LVS_NOSORTHEADER);
    let made = Batch {
        ui,
        window,
        way: make(WC_COMBOBOXW, "", dropped, ID_WAY),
        labels: [
            make(WC_STATICW, "", plain, 0),
            make(WC_STATICW, "", plain, 0),
        ],
        inputs: [
            make(WC_EDITW, "", typed, ID_FIRST),
            make(WC_EDITW, "", typed, ID_SECOND),
        ],
        list: make(WC_LISTVIEWW, "", rows, 13),
        note: make(WC_STATICW, "", plain, 0),
        yes: make(
            WC_BUTTONW,
            "Đổi tên",
            WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
            IDOK.0 as usize,
        ),
        no: make(WC_BUTTONW, "Hủy", WS_TABSTOP, IDCANCEL.0 as usize),
        items,
        others,
        changes: Vec::new(),
        text: Vec::new(),
        is_agreed: false,
    };
    for way in Way::ALL {
        let label = HSTRING::from(way.label());
        send(made.way, CB_ADDSTRING, 0, label.as_ptr() as isize);
    }
    send(made.way, CB_SETCURSEL, 0, 0);
    let style = (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as usize;
    send(
        made.list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        style,
        style as isize,
    );
    for (index, label) in ["Tên cũ", "Tên mới", "Không đổi được vì"]
        .iter()
        .enumerate()
    {
        let mut label: Vec<u16> = label.encode_utf16().chain([0]).collect();
        let column = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH,
            cx: 100,
            pszText: PWSTR(label.as_mut_ptr()),
            ..Default::default()
        };
        send(
            made.list,
            LVM_INSERTCOLUMNW,
            index,
            &raw const column as isize,
        );
    }
    send(made.list, LVM_SETITEMCOUNT, made.items.len(), 0);
    let [first, second] = made.inputs;
    let buttons = [made.way, made.yes, made.no];
    theme::dress(window, &buttons[1..], &[made.way, first, second], made.list);
    BATCH.set(Some(made));
    layout();
    true
}

/// Chạy tới khi cửa sổ đóng. Cửa sổ chính bị khóa trong lúc đó.
fn run(ui: Ui) {
    let Some((window, input)) = batch(|batch| (batch.window, batch.inputs[0])) else {
        return;
    };
    // SAFETY: các cửa sổ của luồng này; `message` là biến cục bộ.
    unsafe {
        let _ = EnableWindow(ui.window, false);
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetFocus(Some(input));
        let mut message = MSG::default();
        while IsWindow(Some(window)).as_bool() {
            match GetMessageW(&mut message, None, 0, 0).0 {
                0 => {
                    // App đang thoát: để vòng chính nhận lại tin này.
                    PostQuitMessage(message.wParam.0 as i32);
                    break;
                }
                -1 => break,
                _ if IsDialogMessageW(window, &message).as_bool() => {}
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
        let _ = EnableWindow(ui.window, true);
        let _ = SetForegroundWindow(ui.window);
    }
}

fn close(is_agreed: bool) {
    let Some((ui, window)) = batch(|batch| {
        batch.is_agreed = is_agreed;
        (batch.ui, batch.window)
    }) else {
        return;
    };
    // SAFETY: mở khóa cửa sổ chính trước, để Windows không đưa app khác lên khi cửa sổ này đóng.
    unsafe {
        let _ = EnableWindow(ui.window, true);
        let _ = DestroyWindow(window);
    }
}

fn chosen(way: HWND) -> Way {
    let index = send(way, CB_GETCURSEL, 0, 0);
    let way = usize::try_from(index).ok().and_then(|at| Way::ALL.get(at));
    way.copied().unwrap_or_default()
}

/// Đổi cách làm: đổi tên các ô gõ và gợi ý sẵn.
fn way_changed() {
    let Some((way, labels, inputs, start)) = batch(|batch| {
        (
            batch.way,
            batch.labels,
            batch.inputs,
            common_start(&batch.items),
        )
    }) else {
        return;
    };
    let way = chosen(way);
    let hints = if way == Way::Number {
        [&*start, "1"]
    } else {
        ["", ""]
    };
    for (input, hint) in inputs.into_iter().zip(hints) {
        set_text(input, hint);
    }
    for (index, name) in way.inputs().into_iter().enumerate() {
        let state = if name.is_some() { SW_SHOW } else { SW_HIDE };
        set_text(labels[index], name.unwrap_or_default());
        // SAFETY: các control của luồng này còn sống.
        unsafe {
            let _ = ShowWindow(labels[index], state);
            let _ = ShowWindow(inputs[index], state);
        }
    }
    update();
}

/// Tính lại mọi tên mới.
fn update() {
    let Some((way, inputs, labels)) = batch(|batch| (batch.way, batch.inputs, batch.labels)) else {
        return;
    };
    let way = chosen(way);
    if text_of(labels[0]).is_empty()
        && let [Some(first), second] = way.inputs()
    {
        set_text(labels[0], first);
        set_text(labels[1], second.unwrap_or_default());
    }
    let [first, second] = inputs.map(text_of);
    let Some((list, note, yes, count, changed, wrong)) = batch(|batch| {
        batch.changes = plan(&batch.items, &batch.others, way, [&first, &second]);
        let wrong = batch
            .changes
            .iter()
            .filter(|change| change.problem.is_some())
            .count();
        let changed = batch
            .changes
            .iter()
            .zip(&batch.items)
            .filter(|(change, (old, _))| change.name != *old)
            .count()
            - wrong;
        let count = batch.items.len();
        (batch.list, batch.note, batch.yes, count, changed, wrong)
    }) else {
        return;
    };
    let text = match (changed, wrong) {
        (0, 0) => "Chưa có tên nào thay đổi.".to_owned(),
        (_, 0) => format!("{changed} mục sẽ đổi tên. Bấm Ctrl+Z để trả lại tên cũ."),
        _ => format!("{changed} mục sẽ đổi tên, {wrong} mục không đổi được nên giữ tên cũ."),
    };
    set_text(note, &text);
    send(list, LVM_REDRAWITEMS, 0, count.max(1) as isize - 1);
    // SAFETY: các control của luồng này còn sống.
    let _ = unsafe { EnableWindow(yes, changed > 0) };
}

fn layout() {
    let Some((ui, window, way, labels, inputs, rows, note, yes, no)) = batch(|batch| {
        (
            batch.ui,
            batch.window,
            batch.way,
            batch.labels,
            batch.inputs,
            batch.list,
            batch.note,
            batch.yes,
            batch.no,
        )
    }) else {
        return;
    };
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ; các control của luồng này còn sống.
    unsafe {
        let _ = GetClientRect(window, &mut area);
        let (gap, row) = (ui.scale(12), ui.scale(26));
        let (width, half) = (area.right - 2 * gap, (area.right - 3 * gap) / 2);
        let place = |control: HWND, x: i32, y: i32, width: i32, height: i32| {
            let _ = MoveWindow(control, x, y, width.max(0), height.max(0), true);
        };
        // Chiều cao của ô chọn gồm cả phần danh sách thả xuống.
        place(way, gap, gap, half, ui.scale(260));
        for (index, (label, input)) in labels.into_iter().zip(inputs).enumerate() {
            let x = gap + (half + gap) * index as i32;
            place(label, x, gap + ui.scale(36), half, ui.scale(18));
            place(input, x, gap + ui.scale(56), half, row);
        }
        let top = gap + ui.scale(94);
        let bottom = area.bottom - gap - ui.scale(30);
        place(rows, gap, top, width, bottom - gap - top);
        let button = ui.scale(100);
        place(no, area.right - gap - button, bottom, button, ui.scale(30));
        let left = area.right - 2 * gap - 2 * button;
        place(yes, left, bottom, button, ui.scale(30));
        place(
            note,
            gap,
            bottom + ui.scale(6),
            left - 2 * gap,
            ui.scale(20),
        );
        // Chừa chỗ cho thanh cuộn.
        let room = width - ui.scale(24);
        for (column, share) in [35, 35, 30].into_iter().enumerate() {
            let wide = (room * share / 100) as isize;
            send(rows, LVM_SETCOLUMNWIDTH, column, wide);
        }
    }
}

fn fill_row(info: &mut NMLVDISPINFOW) {
    if !info.item.mask.contains(LVIF_TEXT) {
        return;
    }
    let row = info.item.iItem as usize;
    batch(|batch| {
        let (Some((old, _)), Some(change)) = (batch.items.get(row), batch.changes.get(row)) else {
            return;
        };
        let text = match info.item.iSubItem {
            0 => old,
            1 => &change.name,
            _ => change.problem.as_deref().unwrap_or_default(),
        };
        batch.text = text.encode_utf16().chain([0]).collect();
        info.item.pszText = PWSTR(batch.text.as_mut_ptr());
    });
}

extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_SIZE => layout(),
        WM_GETMINMAXINFO => {
            // SAFETY: Windows đưa con trỏ hợp lệ trong lúc xử lý tin này.
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let scale = batch(|batch| batch.ui).map_or(1, |ui| ui.scale(1));
            (info.ptMinTrackSize.x, info.ptMinTrackSize.y) = (520 * scale, 360 * scale);
        }
        WM_COMMAND => {
            let (id, code) = (wparam.0 & 0xFFFF, (wparam.0 >> 16) as u32);
            match (id, code) {
                (ID_WAY, CBN_SELCHANGE) => way_changed(),
                (ID_FIRST | ID_SECOND, EN_CHANGE) => update(),
                (id, _) if id == IDOK.0 as usize => close(true),
                (id, _) if id == IDCANCEL.0 as usize => close(false),
                _ => {}
            }
        }
        WM_NOTIFY => {
            // SAFETY: WM_NOTIFY luôn đi với NMHDR; LVN_GETDISPINFOW luôn đi với NMLVDISPINFOW.
            unsafe {
                if (*(lparam.0 as *const NMHDR)).code == LVN_GETDISPINFOW {
                    fill_row(&mut *(lparam.0 as *mut NMLVDISPINFOW));
                }
            }
        }
        WM_ERASEBKGND if theme::is_dark() => {
            theme::erase(window, wparam);
            return LRESULT(1);
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX if theme::is_dark() => {
            return LRESULT(theme::input_color(wparam));
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN if theme::is_dark() => {
            return LRESULT(theme::window_color(wparam));
        }
        WM_CLOSE => close(false),
        // SAFETY: chuyển nguyên thông điệp cho Windows.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
