//! Tạo, xếp chỗ và đọc ghi các control của cửa sổ.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            COLOR_BTNFACE, CreateFontIndirectW, CreateSolidBrush, DeleteObject, GetMonitorInfoW,
            HBRUSH, HDC, HFONT, HGDIOBJ, InvalidateRect, MONITOR_DEFAULTTONULL,
            MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, SetBkColor, SetTextColor,
        },
        System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOTIFY},
        UI::{
            Controls::{
                CCS_NODIVIDER, CCS_NOPARENTALIGN, CCS_NORESIZE, EM_SETCUEBANNER, HDF_SORTDOWN,
                HDF_SORTUP, HDI_FORMAT, HDITEMW, HDM_GETITEMCOUNT, HDM_GETITEMW, HDM_SETITEMW,
                ICC_BAR_CLASSES, ICC_LISTVIEW_CLASSES, ICC_TAB_CLASSES, ICC_TREEVIEW_CLASSES,
                INITCOMMONCONTROLSEX, InitCommonControlsEx, LVCF_FMT, LVCF_SUBITEM, LVCF_TEXT,
                LVCF_WIDTH, LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVM_DELETECOLUMN,
                LVM_GETCOLUMNWIDTH, LVM_GETHEADER, LVM_INSERTCOLUMNW, LVM_SETCALLBACKMASK,
                LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVS_EDITLABELS,
                LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_OWNERDATA, LVS_REPORT,
                LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVSIL_SMALL, SB_SETPARTS, SB_SETTEXTW,
                SBARS_SIZEGRIP, STATUSCLASSNAMEW, SetWindowTheme, TBSTYLE_FLAT, TBSTYLE_LIST,
                TCIF_TEXT, TCITEMW, TCM_DELETEALLITEMS, TCM_INSERTITEMW, TCM_SETCURSEL,
                TCM_SETPADDING, TCS_FOCUSNEVER, TOOLBARCLASSNAMEW, TVS_FULLROWSELECT,
                TVS_NOHSCROLL, TVS_SHOWSELALWAYS, TVS_TRACKSELECT, WC_BUTTONW, WC_EDITW,
                WC_LISTVIEWW, WC_STATICW, WC_TABCONTROLW, WC_TREEVIEWW,
            },
            HiDpi::{GetSystemMetricsForDpi, SystemParametersInfoForDpi},
            Input::KeyboardAndMouse::{EnableWindow, SetFocus},
            WindowsAndMessaging::{
                BS_PUSHBUTTON, CW_USEDEFAULT, CreateWindowExW, ES_AUTOHSCROLL, GetClientRect,
                GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, HICON, HMENU, IDC_ARROW,
                IMAGE_ICON, LR_SHARED, LoadCursorW, LoadImageW, MoveWindow, NONCLIENTMETRICSW,
                RegisterClassExW, SM_CXICON, SM_CXSMICON, SM_CYSMICON, SPI_GETNONCLIENTMETRICS,
                SW_HIDE, SW_SHOW, SYSTEM_METRICS_INDEX, SendMessageW, SetWindowTextW, ShowWindow,
                WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WNDCLASSEXW, WNDPROC, WS_CHILD,
                WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
            },
        },
    },
    core::{Error, HSTRING, PCWSTR, PWSTR, Result, w},
};

use super::{CLASS_NAME, TITLE, crumbs, icons, theme};
use crate::{
    model::{entry::Sort, settings::IconSize},
    win::from_wide,
};

pub const ID_TABS: usize = 1;
pub const ID_CRUMBS: usize = 4;
pub const ID_ADDRESS: usize = 5;
pub const ID_FILTER: usize = 6;
pub const ID_BANNER: usize = 8;
pub const ID_PLACES: usize = 9;
pub const ID_LIST: usize = 10;
pub const ID_STATUS: usize = 11;

const YELLOW: COLORREF = COLORREF(0x00B8_F1FF);

#[derive(Clone, Copy, Default)]
pub struct Ui {
    pub window: HWND,
    pub tabs: HWND,
    pub back: HWND,
    pub forward: HWND,
    pub up: HWND,
    /// Dãy thư mục bấm được; nằm chồng lên ô gõ `address`, mỗi lúc chỉ hiện một cái.
    pub crumbs: HWND,
    pub address: HWND,
    pub filter: HWND,
    pub menu: HWND,
    pub banner: HWND,
    pub places: HWND,
    pub list: HWND,
    pub status: HWND,
    font: HFONT,
    yellow: HBRUSH,
    has_banner: bool,
    dpi: i32,
}

pub fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: con trỏ trong `lparam`, nếu có, do nơi gọi giữ sống tới hết lời gọi.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

pub fn text_of(window: HWND) -> String {
    // SAFETY: vùng nhớ đủ chỗ cho độ dài Windows trả lời, cộng số 0 ở cuối.
    unsafe {
        let mut buffer = vec![0; GetWindowTextLengthW(window) as usize + 1];
        GetWindowTextW(window, &mut buffer);
        from_wide(&buffer).to_string_lossy().into_owned()
    }
}

fn set_text(window: HWND, text: &str) {
    if text_of(window) != text {
        // SAFETY: chuỗi sống tới hết câu lệnh.
        let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text)) };
    }
}

pub fn create_window(
    instance: HINSTANCE,
    procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) -> Result<HWND> {
    // SAFETY: con trỏ là chuỗi tĩnh hoặc biến cục bộ; `procedure` có đúng chữ ký.
    unsafe {
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_TREEVIEW_CLASSES | ICC_TAB_CLASSES | ICC_BAR_CLASSES,
        });
        let procedure: WNDPROC = Some(procedure);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: procedure,
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: app_icon(instance, SM_CXICON),
            hIconSm: app_icon(instance, SM_CXSMICON),
            // Theo tài liệu của WNDCLASSEXW: màu hệ thống phải cộng thêm 1.
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1000,
            640,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// Icon trong file exe (`build.rs` đặt mã 1), đúng cỡ theo màn hình.
fn app_icon(instance: HINSTANCE, metric: SYSTEM_METRICS_INDEX) -> HICON {
    // Quy ước MAKEINTRESOURCE: mã tài nguyên được truyền dưới dạng con trỏ.
    let id = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: `id` là mã số, Windows không đọc nó như con trỏ.
    unsafe {
        let size = GetSystemMetrics(metric);
        LoadImageW(Some(instance), id, IMAGE_ICON, size, size, LR_SHARED)
            .map_or(HICON::default(), |handle| HICON(handle.0))
    }
}

pub fn create(window: HWND, instance: HINSTANCE) -> Result<Ui> {
    let make = |class: PCWSTR, text: PCWSTR, style: u32, edge: WINDOW_EX_STYLE, id: usize| {
        // SAFETY: tên lớp và chữ là chuỗi tĩnh; `window` là cửa sổ cha còn sống.
        unsafe {
            CreateWindowExW(
                edge,
                class,
                text,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as *mut _)),
                Some(instance),
                None,
            )
        }
    };
    let none = WINDOW_EX_STYLE::default();
    let edge = WS_EX_CLIENTEDGE;
    let button = BS_PUSHBUTTON as u32;
    let input = (WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32)).0;
    let ui = Ui {
        window,
        tabs: make(WC_TABCONTROLW, w!(""), TCS_FOCUSNEVER, none, ID_TABS)?,
        back: make(
            WC_BUTTONW,
            w!("◀"),
            button,
            none,
            super::menus::Command::Back.id(),
        )?,
        forward: make(
            WC_BUTTONW,
            w!("▶"),
            button,
            none,
            super::menus::Command::Forward.id(),
        )?,
        up: make(
            WC_BUTTONW,
            w!("▲"),
            button,
            none,
            super::menus::Command::Up.id(),
        )?,
        crumbs: make(
            TOOLBARCLASSNAMEW,
            w!(""),
            TBSTYLE_FLAT | TBSTYLE_LIST | (CCS_NOPARENTALIGN | CCS_NORESIZE | CCS_NODIVIDER) as u32,
            none,
            ID_CRUMBS,
        )?,
        address: make(WC_EDITW, w!(""), input, edge, ID_ADDRESS)?,
        filter: make(WC_EDITW, w!(""), input, edge, ID_FILTER)?,
        menu: make(
            WC_BUTTONW,
            w!("Menu ▾"),
            button,
            none,
            super::menus::Command::Menu.id(),
        )?,
        banner: make(
            WC_STATICW,
            w!(""),
            SS_NOTIFY.0 | SS_CENTERIMAGE.0 | SS_ENDELLIPSIS.0,
            none,
            ID_BANNER,
        )?,
        places: make(
            WC_TREEVIEWW,
            w!(""),
            WS_TABSTOP.0 | TVS_FULLROWSELECT | TVS_SHOWSELALWAYS | TVS_TRACKSELECT | TVS_NOHSCROLL,
            edge,
            ID_PLACES,
        )?,
        list: make(
            WC_LISTVIEWW,
            w!(""),
            WS_TABSTOP.0
                | LVS_REPORT
                | LVS_OWNERDATA
                | LVS_SHOWSELALWAYS
                | LVS_EDITLABELS
                | LVS_SHAREIMAGELISTS,
            edge,
            ID_LIST,
        )?,
        status: make(STATUSCLASSNAMEW, w!(""), SBARS_SIZEGRIP, none, ID_STATUS)?,
        // SAFETY: chổi sống tới khi app thoát.
        yellow: unsafe { CreateSolidBrush(YELLOW) },
        dpi: 96,
        ..Default::default()
    };
    crumbs::prepare(ui.crumbs);
    // SAFETY: các cửa sổ vừa tạo; chuỗi tĩnh.
    unsafe {
        let _ = ShowWindow(ui.address, SW_HIDE);
        let _ = SetWindowTheme(ui.list, w!("Explorer"), None);
        let _ = SetWindowTheme(ui.places, w!("Explorer"), None);
    }
    send(ui.filter, EM_SETCUEBANNER, 1, theme::FILTER_HINT.0 as isize);
    let style = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
    send(
        ui.list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        style as usize,
        style as isize,
    );
    send(
        ui.list,
        LVM_SETIMAGELIST,
        LVSIL_SMALL as usize,
        icons::system_list().0,
    );
    send(
        ui.list,
        LVM_SETCALLBACKMASK,
        super::list::CALLBACK_STATES as usize,
        0,
    );
    for (index, (name, format)) in [
        (w!("Tên"), LVCFMT_LEFT),
        (w!("Ngày sửa"), LVCFMT_LEFT),
        (w!("Loại"), LVCFMT_LEFT),
        (w!("Cỡ"), LVCFMT_RIGHT),
    ]
    .iter()
    .enumerate()
    {
        let column = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT | LVCF_SUBITEM,
            fmt: *format,
            cx: 100,
            pszText: PWSTR(name.0.cast_mut()),
            iSubItem: index as i32,
            ..Default::default()
        };
        send(
            ui.list,
            LVM_INSERTCOLUMNW,
            index,
            &raw const column as isize,
        );
    }
    theme::start(ui);
    Ok(ui)
}

/// Chỗ đặt cửa sổ; nếu màn hình cũ không còn thì đặt giữa màn hình chính.
pub fn on_screen(x: i32, y: i32, width: i32, height: i32) -> (i32, i32, i32, i32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` là biến cục bộ, cỡ đã điền.
    unsafe {
        let title = POINT {
            x: x.saturating_add(60),
            y: y.saturating_add(10),
        };
        if x != i32::MIN && !MonitorFromPoint(title, MONITOR_DEFAULTTONULL).is_invalid() {
            return (x, y, width, height);
        }
        let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(main, &mut info);
    }
    let area = info.rcWork;
    let (wide, high) = (area.right - area.left, area.bottom - area.top);
    if wide <= 0 || high <= 0 {
        return (0, 0, width, height);
    }
    let (width, height) = (width.min(wide), height.min(high));
    (
        area.left + (wide - width) / 2,
        area.top + (high - height) / 2,
        width,
        height,
    )
}

/// Số của cột "Nằm trong", sau bốn cột luôn có.
pub const PLACE: usize = 4;

fn header_of(list: HWND) -> HWND {
    HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _)
}
fn has_place(list: HWND) -> bool {
    send(header_of(list), HDM_GETITEMCOUNT, 0, 0) > PLACE as isize
}
/// Số của cột ở một vị trí; ngược lại với `Ui::position`.
pub fn field_at(list: HWND, position: i32) -> usize {
    match position {
        ..=0 => 0,
        1 if has_place(list) => PLACE,
        _ => position as usize - usize::from(has_place(list)),
    }
}

impl Ui {
    fn scale(&self, value: i32) -> i32 {
        value * self.dpi / 96
    }

    pub fn set_dpi(&mut self, dpi: i32) {
        self.dpi = dpi.max(48);
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        let old = self.font;
        // SAFETY: `metrics` đúng cỡ; phông cũ chỉ xóa sau khi mọi control đã nhận phông mới.
        unsafe {
            let _ = SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&raw mut metrics).cast()),
                0,
                self.dpi as u32,
            );
            self.font = CreateFontIndirectW(&metrics.lfMessageFont);
        }
        for control in [
            self.tabs,
            self.back,
            self.forward,
            self.up,
            self.crumbs,
            self.address,
            self.filter,
            self.menu,
            self.banner,
            self.places,
            self.list,
            self.status,
        ] {
            send(control, WM_SETFONT, self.font.0 as usize, 1);
        }
        if !old.is_invalid() {
            // SAFETY: không control nào còn dùng phông này.
            let _ = unsafe { DeleteObject(HGDIOBJ(old.0)) };
        }
        let padding = self.scale(12) | self.scale(4) << 16;
        send(self.tabs, TCM_SETPADDING, 0, padding as isize);
    }

    pub fn change_dpi(&mut self, dpi: i32) {
        let columns = self.columns();
        self.set_dpi(dpi);
        self.set_columns(columns);
    }

    /// Độ rộng cột tính theo màn hình 96 dpi.
    pub fn columns(&self) -> [i32; 4] {
        [0, 1, 2, 3].map(|index| {
            send(self.list, LVM_GETCOLUMNWIDTH, self.position(index), 0) as i32 * 96 / self.dpi
        })
    }
    pub fn set_columns(&self, widths: [i32; 4]) {
        for (index, width) in widths.into_iter().enumerate() {
            send(
                self.list,
                LVM_SETCOLUMNWIDTH,
                self.position(index),
                self.scale(width) as isize,
            );
        }
    }

    /// Vị trí của cột tên, ngày, loại, cỡ (0 tới 3) khi có thể có cột "Nằm trong" đứng thứ hai.
    fn position(&self, field: usize) -> usize {
        field + usize::from(field > 0 && has_place(self.list))
    }
    /// Cột "Nằm trong", chỉ có khi đang tìm trong thư mục con.
    pub fn show_place_column(&self, shown: bool) {
        if shown == has_place(self.list) {
            return;
        }
        if shown {
            let column = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT | LVCF_SUBITEM,
                fmt: LVCFMT_LEFT,
                cx: self.scale(260),
                pszText: PWSTR(w!("Nằm trong").0.cast_mut()),
                iSubItem: 1,
                ..Default::default()
            };
            send(self.list, LVM_INSERTCOLUMNW, 1, &raw const column as isize);
        } else {
            send(self.list, LVM_DELETECOLUMN, 1, 0);
        }
        self.repaint_list();
    }

    pub fn set_icons(&self, size: IconSize) {
        let list = icons::list_of(size);
        send(self.list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, list.0);
        // SAFETY: control còn sống. Xóa cả nền vì dòng đã đổi chiều cao.
        let _ = unsafe { InvalidateRect(Some(self.list), None, true) };
    }

    /// Mũi tên ở đầu cột đang sắp xếp.
    pub fn set_sort(&self, sort: Sort) {
        let header = header_of(self.list);
        for field in 0..4 {
            let index = self.position(field);
            let mut item = HDITEMW {
                mask: HDI_FORMAT,
                ..Default::default()
            };
            send(header, HDM_GETITEMW, index, &raw mut item as isize);
            item.fmt.0 &= !(HDF_SORTUP.0 | HDF_SORTDOWN.0);
            if field == sort.column as usize {
                item.fmt.0 |= if sort.descending {
                    HDF_SORTDOWN.0
                } else {
                    HDF_SORTUP.0
                };
            }
            send(header, HDM_SETITEMW, index, &raw const item as isize);
        }
    }

    pub fn layout(&self) {
        let mut area = RECT::default();
        // SAFETY: các cửa sổ con còn sống; `area` là biến cục bộ.
        unsafe {
            let _ = GetClientRect(self.window, &mut area);
            let (width, height) = (area.right, area.bottom);
            let gap = self.scale(4);
            let row = GetSystemMetricsForDpi(SM_CYSMICON, self.dpi as u32) + self.scale(10);
            let tabs = row + self.scale(2);
            let place = |control: HWND, x: i32, y: i32, w: i32, h: i32| {
                let _ = MoveWindow(control, x, y, w.max(0), h.max(0), true);
            };
            place(self.tabs, gap, gap, width - 2 * gap, tabs);
            let mut y = gap + tabs + gap;
            let square = row + self.scale(4);
            let (filter, menu) = (self.scale(200), self.scale(76));
            place(self.back, gap, y, square, row);
            place(self.forward, gap + square, y, square, row);
            place(self.up, gap + 2 * square, y, square, row);
            let left = 2 * gap + 3 * square;
            let right = width - gap - menu - gap - filter;
            place(self.address, left, y, right - gap - left, row);
            place(self.crumbs, left, y, right - gap - left, row);
            crumbs::fit(self.crumbs);
            place(self.filter, right, y, filter, row);
            place(self.menu, width - gap - menu, y, menu, row);
            y += row + gap;
            let _ = ShowWindow(self.banner, if self.has_banner { SW_SHOW } else { SW_HIDE });
            if self.has_banner {
                place(self.banner, 0, y, width, row);
                y += row;
            }
            let bar = row;
            place(self.status, 0, height - bar, width, bar);
            let side = self.scale(210);
            place(self.places, 0, y, side, height - bar - y);
            place(self.list, side, y, width - side, height - bar - y);
            let parts = [width / 3, -1];
            send(
                self.status,
                SB_SETPARTS,
                parts.len(),
                parts.as_ptr() as isize,
            );
        }
    }

    pub fn set_status(&self, left: &str, right: &str) {
        for (index, text) in [left, right].into_iter().enumerate() {
            let text = HSTRING::from(text);
            send(self.status, SB_SETTEXTW, index, text.as_ptr() as isize);
        }
    }

    pub fn set_tabs(&self, names: &[String], active: usize) {
        send(self.tabs, TCM_DELETEALLITEMS, 0, 0);
        for (index, name) in names.iter().map(String::as_str).chain(["+"]).enumerate() {
            let text = HSTRING::from(name);
            let item = TCITEMW {
                mask: TCIF_TEXT,
                pszText: PWSTR(text.as_ptr().cast_mut()),
                ..Default::default()
            };
            send(self.tabs, TCM_INSERTITEMW, index, &raw const item as isize);
        }
        send(self.tabs, TCM_SETCURSEL, active, 0);
    }

    pub fn set_address(&self, folder: &Path) {
        set_text(self.address, &folder.to_string_lossy());
        crumbs::show(self.crumbs, folder);
        let title = match folder.file_name() {
            Some(name) => format!("{} - QCfile", name.to_string_lossy()),
            None => format!("{} - QCfile", folder.display()),
        };
        set_text(self.window, &title);
    }
    /// Đổi giữa ô gõ đường dẫn và dãy thư mục.
    pub fn show_address_box(&self, typing: bool) {
        let (shown, hidden) = if typing {
            (self.address, self.crumbs)
        } else {
            (self.crumbs, self.address)
        };
        // SAFETY: hai control còn sống.
        unsafe {
            let _ = ShowWindow(hidden, SW_HIDE);
            let _ = ShowWindow(shown, SW_SHOW);
        }
    }
    pub fn set_filter(&self, text: &str) {
        set_text(self.filter, text);
    }

    pub fn set_navigation(&self, back: bool, forward: bool, up: bool) {
        for (button, enabled) in [(self.back, back), (self.forward, forward), (self.up, up)] {
            // SAFETY: nút còn sống.
            let _ = unsafe { EnableWindow(button, enabled) };
        }
    }

    pub fn set_banner(&mut self, text: Option<&str>) {
        self.has_banner = text.is_some();
        if let Some(text) = text {
            set_text(self.banner, &format!("   {text}"));
        }
        self.layout();
    }

    /// Màu vàng cho dải chế độ thử. `None` là control khác.
    pub fn banner_color(&self, control: HWND, dc: WPARAM) -> Option<isize> {
        if control != self.banner {
            return None;
        }
        if theme::is_dark() {
            return Some(theme::color(dc, theme::BANNER));
        }
        let dc = HDC(dc.0 as *mut _);
        // SAFETY: DC do WM_CTLCOLORSTATIC đưa.
        unsafe {
            SetBkColor(dc, YELLOW);
            SetTextColor(dc, COLORREF(0));
        }
        Some(self.yellow.0 as isize)
    }

    pub fn focus_list(&self) {
        self.focus(self.list);
    }
    pub fn focus(&self, control: HWND) {
        // SAFETY: control còn sống, cùng luồng.
        let _ = unsafe { SetFocus(Some(control)) };
    }
    pub fn repaint_list(&self) {
        // SAFETY: control còn sống.
        let _ = unsafe { InvalidateRect(Some(self.list), None, false) };
    }
}
