//! Giao diện sáng hay tối theo Windows. Lúc sáng thì để Windows vẽ hết như thường; lúc tối thì đổi
//! màu, và tự vẽ những control mà Windows 10 không có bản tối: tab, thanh địa chỉ, dòng trạng thái.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::{
                BeginPaint, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, DC_BRUSH,
                DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
                DT_SINGLELINE, DT_VCENTER, DrawTextW, EndPaint, FillRect, GetDC, GetStockObject,
                GetSysColor, HBRUSH, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN,
                RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, ReleaseDC, SelectObject,
                SetBkColor, SetBkMode, SetDCBrushColor, SetTextColor, TRANSPARENT,
            },
        },
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{
                CDDS_ITEMPREPAINT, CDDS_POSTPAINT, CDDS_PREPAINT, CDIS_DISABLED, CDIS_FOCUS,
                CDIS_HOT, CDIS_SELECTED, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT,
                CDRF_SKIPDEFAULT, EM_GETRECT, EM_SETCUEBANNER, HDF_JUSTIFYMASK, HDF_RIGHT,
                HDF_SORTDOWN, HDF_SORTUP, HDI_FORMAT, HDI_TEXT, HDITEMW, HDM_GETITEMCOUNT,
                HDM_GETITEMRECT, HDM_GETITEMW, LVM_GETHEADER, LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR,
                LVM_SETTEXTCOLOR, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMCUSTOMDRAW_DRAW_STATE_FLAGS,
                NMHDR, SB_GETRECT, SB_GETTEXTW, SetWindowTheme, TB_GETBUTTONTEXTW, TCIF_TEXT,
                TCITEMW, TCM_GETCURSEL, TCM_GETITEMCOUNT, TCM_GETITEMRECT, TCM_GETITEMW,
                TVM_SETBKCOLOR, TVM_SETTEXTCOLOR,
            },
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                GWL_EXSTYLE, GetClientRect, GetWindowLongPtrW, SPI_GETHIGHCONTRAST,
                SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
                SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, WM_CTLCOLOREDIT,
                WM_ERASEBKGND, WM_GETFONT, WM_NOTIFY, WM_PAINT, WS_EX_CLIENTEDGE,
            },
        },
    },
    core::{BOOL, PCSTR, PCWSTR, PWSTR, w},
};

use super::controls::{ID_FILTER, ID_LIST, ID_STATUS, ID_TABS, Ui, send, text_of};

const fn gray(level: u32) -> COLORREF {
    COLORREF(level << 16 | level << 8 | level)
}
/// Nền cửa sổ, nền danh sách, nền cột trái.
const WINDOW: COLORREF = gray(0x2B);
const FIELD: COLORREF = gray(0x20);
const SIDE: COLORREF = gray(0x19);
const HOT: COLORREF = gray(0x45);
const LINE: COLORREF = gray(0x50);
const TEXT: COLORREF = gray(0xF0);
const FAINT: COLORREF = gray(0xB4);
/// Chữ chính, chữ phụ và nền của vùng nội dung lúc tối.
pub const DARK_CONTENT: [COLORREF; 3] = [TEXT, FAINT, FIELD];
/// Dải chế độ thử, màu viết theo thứ tự xanh dương, xanh lá, đỏ.
pub const BANNER: COLORREF = COLORREF(0x0000_3C56);

/// Lời gợi ý trong ô lọc khi chưa gõ gì.
pub const FILTER_HINT: PCWSTR = w!("Tìm trong thư mục này");

thread_local! {
    static DARK: Cell<bool> = const { Cell::new(false) };
}

pub fn is_dark() -> bool {
    DARK.get()
}

/// Người dùng đang để app ở chế độ tối. Chế độ tương phản cao có màu riêng nên không tính.
fn wants_dark() -> bool {
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: chuỗi tĩnh; mọi con trỏ là biến cục bộ, cỡ đã điền. Đọc lỗi thì giữ giá trị "sáng".
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        );
        let _ = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            Default::default(),
        );
    }
    light == 0 && contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 == 0
}

/// Gắn các hàm vẽ rồi chọn màu, trước khi cửa sổ hiện ra.
pub fn start(ui: Ui) {
    for (control, id) in [
        (ui.tabs, ID_TABS),
        (ui.status, ID_STATUS),
        (ui.filter, ID_FILTER),
        (ui.list, ID_LIST),
    ] {
        // SAFETY: control của luồng này; hàm vẽ là hàm tĩnh, không cần dữ liệu kèm theo.
        let _ = unsafe { SetWindowSubclass(control, Some(paint_control), id, 0) };
    }
    if wants_dark() {
        DARK.set(true);
        apply(ui);
    }
}

/// Màu menu cho tiến trình chỉ có menu.
pub fn prepare_menus(window: HWND) {
    allow_dark(&[window], wants_dark());
}

/// Windows báo có cài đặt đổi: đổi màu ngay nếu là đổi sáng, tối.
pub fn refresh(ui: Ui) {
    let dark = wants_dark();
    if DARK.replace(dark) != dark {
        apply(ui);
    }
}

/// Menu chuột phải và thanh cuộn chỉ có bản tối qua ba hàm không có tên của `uxtheme.dll`. Nhiều app
/// dùng chúng từ Windows 10 1903. Máy không có thì bỏ qua: menu sáng, app vẫn chạy.
fn allow_dark(controls: &[HWND], dark: bool) {
    const ALLOW_WINDOW: usize = 133;
    const SET_APP_MODE: usize = 135;
    const FLUSH_MENUS: usize = 136;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if !has_dark_menus() {
        return;
    }
    // SAFETY: số thứ tự và kiểu hàm đúng từ bản 18362, đã kiểm ở trên; `uxtheme.dll` được nạp sẵn vì
    // app gọi `SetWindowTheme`.
    unsafe {
        let Ok(library) = GetModuleHandleW(w!("uxtheme.dll")) else {
            return;
        };
        let find =
            |ordinal: usize| GetProcAddress(library, PCSTR(std::ptr::without_provenance(ordinal)));
        let (Some(allow), Some(set_mode), Some(flush)) =
            (find(ALLOW_WINDOW), find(SET_APP_MODE), find(FLUSH_MENUS))
        else {
            return;
        };
        let allow: unsafe extern "system" fn(HWND, u8) -> u8 = std::mem::transmute(allow);
        let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
        let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
        set_mode(if dark { FORCE_DARK } else { FORCE_LIGHT });
        for control in controls {
            allow(*control, dark.into());
        }
        flush();
    }
}

/// Windows 10 1903 (bản 18362) trở lên.
fn has_dark_menus() -> bool {
    let mut text = [0u16; 16];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: chuỗi tĩnh; bộ đệm và cỡ của nó là biến cục bộ.
    let read = unsafe {
        RegGetValueW(
            windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let build = crate::win::from_wide(&text);
    read.is_ok()
        && build
            .to_string_lossy()
            .parse()
            .is_ok_and(|build: u32| build >= 18362)
}

fn header(ui: Ui) -> HWND {
    HWND(send(ui.list, LVM_GETHEADER, 0, 0) as *mut _)
}

fn apply(ui: Ui) {
    let dark = is_dark();
    allow_dark(
        &[
            ui.window,
            ui.back,
            ui.forward,
            ui.up,
            ui.find,
            ui.menu,
            ui.address,
            ui.filter,
            ui.places,
            ui.list,
            ui.preview,
            header(ui),
        ],
        dark,
    );
    let none = PCWSTR::null();
    let pick = |in_dark: PCWSTR, in_light: PCWSTR| if dark { in_dark } else { in_light };
    let explorer = pick(w!("DarkMode_Explorer"), w!("Explorer"));
    let button = pick(w!("DarkMode_Explorer"), none);
    let input = pick(w!("DarkMode_CFD"), none);
    let (field, side, text) = if dark {
        (FIELD, SIDE, TEXT)
    } else {
        // SAFETY: hàm không có điều kiện gì.
        let (back, text) = unsafe { (GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_WINDOWTEXT)) };
        (COLORREF(back), COLORREF(back), COLORREF(text))
    };
    // SAFETY: mọi control còn sống, cùng luồng; tên giao diện là chuỗi tĩnh.
    unsafe {
        let title = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(
            ui.window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const title).cast(),
            size_of::<BOOL>() as u32,
        );
        for (control, name) in [
            (ui.back, button),
            (ui.forward, button),
            (ui.up, button),
            (ui.find, button),
            (ui.menu, button),
            (ui.preview, explorer),
            (ui.address, input),
            (ui.filter, input),
            (ui.places, explorer),
            (ui.list, explorer),
            (header(ui), pick(w!("DarkMode_ItemsView"), none)),
        ] {
            let _ = SetWindowTheme(control, name, None);
        }
        // Viền lõm của Windows luôn sáng, nên lúc tối thì bỏ.
        for control in [ui.places, ui.list, ui.preview] {
            let edge = WS_EX_CLIENTEDGE.0 as isize;
            let style = GetWindowLongPtrW(control, GWL_EXSTYLE) & !edge;
            SetWindowLongPtrW(
                control,
                GWL_EXSTYLE,
                if dark { style } else { style | edge },
            );
            let _ = SetWindowPos(
                control,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        // Windows vẽ lời gợi ý màu xám đậm, khó đọc trên nền tối: lúc tối app tự vẽ.
        let hint = pick(w!(""), FILTER_HINT);
        send(ui.filter, EM_SETCUEBANNER, 1, hint.0 as isize);
        send(ui.list, LVM_SETBKCOLOR, 0, field.0 as isize);
        send(ui.list, LVM_SETTEXTBKCOLOR, 0, field.0 as isize);
        send(ui.list, LVM_SETTEXTCOLOR, 0, text.0 as isize);
        send(ui.places, TVM_SETBKCOLOR, 0, side.0 as isize);
        send(ui.places, TVM_SETTEXTCOLOR, 0, text.0 as isize);
        let _ = RedrawWindow(
            Some(ui.window),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
        );
    }
}

/// Màu chữ và nền của ô gõ, nút và dải thông báo. Trả về chổi tô nền.
pub fn color(dc: WPARAM, back: COLORREF) -> isize {
    let dc = HDC(dc.0 as *mut _);
    // SAFETY: DC do thông điệp WM_CTLCOLOR... đưa, còn dùng được tới khi xử lý xong.
    unsafe {
        SetTextColor(dc, TEXT);
        SetBkColor(dc, back);
        SetDCBrushColor(dc, back);
        GetStockObject(DC_BRUSH).0 as isize
    }
}
pub fn input_color(dc: WPARAM) -> isize {
    color(dc, FIELD)
}
pub fn window_color(dc: WPARAM) -> isize {
    color(dc, WINDOW)
}

/// Màu của vùng nội dung: chữ chính, chữ phụ và nền.
pub fn content_colors() -> [COLORREF; 3] {
    if is_dark() {
        return DARK_CONTENT;
    }
    // SAFETY: hàm không có điều kiện gì.
    unsafe {
        [COLOR_WINDOWTEXT, COLOR_GRAYTEXT, COLOR_WINDOW].map(|index| COLORREF(GetSysColor(index)))
    }
}
/// Màu chữ của dòng tiêu đề nhóm.
pub fn heading_color() -> COLORREF {
    // Xanh đậm trên nền sáng, xanh nhạt trên nền tối.
    COLORREF(if is_dark() { 0x00FF_CC99 } else { 0x0099_3300 })
}
/// Nền và chữ của một control nằm trong vùng nội dung, trả lời cho WM_CTLCOLOR...
pub fn content_color(dc: WPARAM) -> isize {
    let [text, _, back] = content_colors();
    let brush = color(dc, back);
    // SAFETY: DC do thông điệp đưa.
    unsafe { SetTextColor(HDC(dc.0 as *mut _), text) };
    brush
}

/// Màu cho một cửa sổ riêng của app, ví dụ bảng đổi tên. Gọi lại được khi đổi sáng, tối.
pub fn dress(window: HWND, buttons: &[HWND], inputs: &[HWND], list: HWND) {
    let dark = is_dark();
    allow_dark(&[&[window, list], buttons, inputs].concat(), dark);
    let [text, _, back] = content_colors();
    let pick = |in_dark: PCWSTR, in_light: PCWSTR| if dark { in_dark } else { in_light };
    // SAFETY: mọi control còn sống, cùng luồng; tên giao diện là chuỗi tĩnh; hàm vẽ là hàm tĩnh.
    unsafe {
        let title = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const title).cast(),
            size_of::<BOOL>() as u32,
        );
        for button in buttons {
            let _ = SetWindowTheme(*button, pick(w!("DarkMode_Explorer"), PCWSTR::null()), None);
        }
        for input in inputs {
            let _ = SetWindowTheme(*input, pick(w!("DarkMode_CFD"), PCWSTR::null()), None);
        }
        let _ = SetWindowTheme(list, pick(w!("DarkMode_Explorer"), w!("Explorer")), None);
        let _ = SetWindowSubclass(list, Some(paint_control), ID_LIST, 0);
    }
    send(list, LVM_SETBKCOLOR, 0, back.0 as isize);
    send(list, LVM_SETTEXTBKCOLOR, 0, back.0 as isize);
    send(list, LVM_SETTEXTCOLOR, 0, text.0 as isize);
}

pub fn fill(dc: HDC, area: &RECT, color: COLORREF) {
    // SAFETY: `dc` đang được vẽ; chổi có sẵn của Windows, không phải xóa.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, area, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

fn client(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(window, &mut area) };
    area
}

pub fn erase(window: HWND, dc: WPARAM) {
    fill(HDC(dc.0 as *mut _), &client(window), WINDOW);
}

pub fn write(dc: HDC, text: &[u16], mut area: RECT, color: COLORREF, format: DRAW_TEXT_FORMAT) {
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    let mut text = text[..end].to_vec();
    if text.is_empty() {
        return;
    }
    // SAFETY: `dc` đang được vẽ; chuỗi và khung là biến cục bộ. Không có cờ nào khiến hàm ghi dài thêm.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            format | DT_SINGLELINE | DT_VCENTER,
        );
    }
}

/// Tự vẽ dãy thư mục trên thanh địa chỉ. `None` là để Windows vẽ.
pub fn draw_crumbs(header: &NMHDR, lparam: LPARAM) -> Option<isize> {
    if !is_dark() || header.code != NM_CUSTOMDRAW {
        return None;
    }
    // SAFETY: NM_CUSTOMDRAW luôn đi với một cấu trúc bắt đầu bằng NMCUSTOMDRAW.
    let info = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
    match info.dwDrawStage {
        CDDS_PREPAINT => {
            fill(info.hdc, &client(header.hwndFrom), WINDOW);
            Some(CDRF_NOTIFYITEMDRAW as isize)
        }
        CDDS_ITEMPREPAINT => {
            let id = info.dwItemSpec;
            // Hỏi độ dài trước: tên thư mục có thể dài.
            let length = send(header.hwndFrom, TB_GETBUTTONTEXTW, id, 0).max(0) as usize;
            let mut text = vec![0u16; length + 1];
            send(
                header.hwndFrom,
                TB_GETBUTTONTEXTW,
                id,
                text.as_mut_ptr() as isize,
            );
            let hot = info.uItemState.0 & CDIS_HOT.0 != 0;
            // Nút thấp hơn thanh: lấy cả chiều cao để chữ ngang hàng với các nút bên cạnh.
            let bar = client(header.hwndFrom);
            let mut area = info.rc;
            (area.top, area.bottom) = (bar.top, bar.bottom);
            fill(info.hdc, &area, if hot { HOT } else { WINDOW });
            let font = send(header.hwndFrom, WM_GETFONT, 0, 0);
            // SAFETY: DC đang dùng để vẽ nút này; phông do thanh giữ. Trả lại phông cũ ngay sau đó.
            unsafe {
                let old = SelectObject(info.hdc, HGDIOBJ(font as *mut _));
                write(info.hdc, &text, area, TEXT, DT_CENTER | DT_NOPREFIX);
                SelectObject(info.hdc, old);
            }
            Some(CDRF_SKIPDEFAULT as isize)
        }
        _ => Some(CDRF_DODEFAULT as isize),
    }
}

/// Đứng trước thủ tục của tab, dòng trạng thái và danh sách để vẽ phần tối.
extern "system" fn paint_control(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: chuyển nguyên thông điệp cho thủ tục gốc; con trỏ trong `lparam` đúng kiểu theo từng
    // thông điệp và chỉ dùng trong lúc xử lý.
    unsafe {
        if !is_dark() {
            return DefSubclassProc(window, message, wparam, lparam);
        }
        match message {
            WM_PAINT if id == ID_FILTER => {
                let result = DefSubclassProc(window, message, wparam, lparam);
                draw_hint(window);
                result
            }
            WM_PAINT if id != ID_LIST => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                let font = send(window, WM_GETFONT, 0, 0);
                let old = SelectObject(dc, HGDIOBJ(font as *mut _));
                if id == ID_TABS {
                    draw_tabs(window, dc);
                } else {
                    draw_status(window, dc);
                }
                SelectObject(dc, old);
                let _ = EndPaint(window, &paint);
                LRESULT(0)
            }
            WM_ERASEBKGND if matches!(id, ID_TABS | ID_STATUS) => LRESULT(1),
            // Ô đổi tên tại chỗ.
            WM_CTLCOLOREDIT if id == ID_LIST => LRESULT(input_color(wparam)),
            WM_NOTIFY if id == ID_LIST && (*(lparam.0 as *const NMHDR)).code == NM_CUSTOMDRAW => {
                let info = &*(lparam.0 as *const NMCUSTOMDRAW);
                match info.dwDrawStage {
                    CDDS_PREPAINT => {
                        fill(info.hdc, &client(info.hdr.hwndFrom), FIELD);
                        LRESULT((CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize)
                    }
                    CDDS_POSTPAINT => {
                        // Phần trống bên phải cột cuối.
                        let header = info.hdr.hwndFrom;
                        let count = send(header, HDM_GETITEMCOUNT, 0, 0);
                        let mut last = RECT::default();
                        let index = count.max(1) as usize - 1;
                        send(header, HDM_GETITEMRECT, index, &raw mut last as isize);
                        let mut rest = client(header);
                        rest.left = last.right;
                        fill(info.hdc, &rest, FIELD);
                        LRESULT(CDRF_DODEFAULT as isize)
                    }
                    CDDS_ITEMPREPAINT => {
                        draw_heading(info);
                        LRESULT(CDRF_SKIPDEFAULT as isize)
                    }
                    _ => LRESULT(CDRF_DODEFAULT as isize),
                }
            }
            _ => DefSubclassProc(window, message, wparam, lparam),
        }
    }
}

/// Một ô ở đầu cột, kèm mũi tên của cột đang sắp xếp.
fn draw_heading(info: &NMCUSTOMDRAW) {
    let mut text = [0u16; 64];
    let mut item = HDITEMW {
        mask: HDI_TEXT | HDI_FORMAT,
        pszText: PWSTR(text.as_mut_ptr()),
        cchTextMax: text.len() as i32,
        ..Default::default()
    };
    let window = info.hdr.hwndFrom;
    send(
        window,
        HDM_GETITEMW,
        info.dwItemSpec,
        &raw mut item as isize,
    );
    let mut label = crate::win::from_wide(&text).to_string_lossy().into_owned();
    if item.fmt.0 & HDF_SORTUP.0 != 0 {
        label += "  ▲";
    } else if item.fmt.0 & HDF_SORTDOWN.0 != 0 {
        label += "  ▼";
    }
    let hot = info.uItemState.0 & (CDIS_HOT.0 | CDIS_SELECTED.0) != 0;
    let mut area = info.rc;
    fill(info.hdc, &area, LINE);
    area.right -= 1;
    fill(info.hdc, &area, if hot { HOT } else { FIELD });
    area.left += 6;
    area.right -= 6;
    let side = if item.fmt.0 & HDF_JUSTIFYMASK.0 == HDF_RIGHT.0 {
        DT_RIGHT
    } else {
        DT_LEFT
    };
    let label: Vec<u16> = label.encode_utf16().collect();
    write(
        info.hdc,
        &label,
        area,
        TEXT,
        side | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
}

/// Tự vẽ nút. `None` là để Windows vẽ.
pub fn draw_button(header: &NMHDR, lparam: LPARAM) -> Option<isize> {
    if !is_dark() || header.code != NM_CUSTOMDRAW {
        return None;
    }
    // SAFETY: NM_CUSTOMDRAW luôn đi với một cấu trúc bắt đầu bằng NMCUSTOMDRAW.
    let info = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
    if info.dwDrawStage != CDDS_PREPAINT {
        return Some(CDRF_DODEFAULT as isize);
    }
    let is = |state: NMCUSTOMDRAW_DRAW_STATE_FLAGS| info.uItemState.0 & state.0 != 0;
    let mut area = info.rc;
    let (edge, back) = match () {
        () if is(CDIS_DISABLED) => (HOT, WINDOW),
        () if is(CDIS_SELECTED) => (FAINT, LINE),
        () if is(CDIS_HOT) => (FAINT, HOT),
        () if is(CDIS_FOCUS) => (FAINT, FIELD),
        () => (LINE, FIELD),
    };
    fill(info.hdc, &area, edge);
    area = RECT {
        left: area.left + 1,
        top: area.top + 1,
        right: area.right - 1,
        bottom: area.bottom - 1,
    };
    fill(info.hdc, &area, back);
    let label: Vec<u16> = text_of(header.hwndFrom).encode_utf16().collect();
    let color = if is(CDIS_DISABLED) { gray(0x78) } else { TEXT };
    write(info.hdc, &label, area, color, DT_CENTER);
    Some(CDRF_SKIPDEFAULT as isize)
}

/// Chữ trong ô lọc đổi: vẽ lại để lời gợi ý hiện ra hay mất đi.
pub fn hint_changed(ui: Ui) {
    if is_dark() {
        // SAFETY: control còn sống.
        let _ = unsafe { InvalidateRect(Some(ui.filter), None, true) };
    }
}

fn draw_hint(window: HWND) {
    if !text_of(window).is_empty() {
        return;
    }
    let mut area = RECT::default();
    send(window, EM_GETRECT, 0, &raw mut area as isize);
    let font = send(window, WM_GETFONT, 0, 0);
    // SAFETY: DC trả lại ngay sau khi vẽ; phông do control giữ.
    unsafe {
        let dc = GetDC(Some(window));
        let old = SelectObject(dc, HGDIOBJ(font as *mut _));
        write(
            dc,
            FILTER_HINT.as_wide(),
            area,
            FAINT,
            DT_LEFT | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        ReleaseDC(Some(window), dc);
    }
}

fn draw_tabs(window: HWND, dc: HDC) {
    let all = client(window);
    fill(dc, &all, WINDOW);
    let selected = send(window, TCM_GETCURSEL, 0, 0);
    for index in 0..send(window, TCM_GETITEMCOUNT, 0, 0) {
        let mut area = RECT::default();
        let mut text = [0u16; 128];
        let mut item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: PWSTR(text.as_mut_ptr()),
            cchTextMax: text.len() as i32,
            ..Default::default()
        };
        send(
            window,
            TCM_GETITEMRECT,
            index as usize,
            &raw mut area as isize,
        );
        send(window, TCM_GETITEMW, index as usize, &raw mut item as isize);
        let is_current = index == selected;
        area.bottom = all.bottom;
        fill(dc, &area, LINE);
        area.left += 1;
        area.top += 1;
        fill(dc, &area, if is_current { FIELD } else { WINDOW });
        write(
            dc,
            &text,
            area,
            if is_current { TEXT } else { FAINT },
            DT_CENTER,
        );
    }
}

fn draw_status(window: HWND, dc: HDC) {
    fill(dc, &client(window), WINDOW);
    for part in 0..2usize {
        let mut area = RECT::default();
        // Dòng trạng thái có thể chứa tên thư mục, nên chừa đủ chỗ cho đường dẫn dài.
        let length = send(
            window,
            windows::Win32::UI::Controls::SB_GETTEXTLENGTHW,
            part,
            0,
        ) & 0xFFFF;
        let mut text = vec![0u16; length as usize + 1];
        send(window, SB_GETRECT, part, &raw mut area as isize);
        send(window, SB_GETTEXTW, part, text.as_mut_ptr() as isize);
        area.left += 4;
        write(
            dc,
            &text,
            area,
            TEXT,
            DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }
}
