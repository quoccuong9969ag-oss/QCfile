//! Vẽ dòng tiêu đề của nhóm trong danh sách.

use windows::Win32::{
    Foundation::{LPARAM, RECT},
    Graphics::Gdi::{
        CreateFontIndirectW, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DeleteObject,
        DrawTextW, FW_SEMIBOLD, GetObjectW, HFONT, HGDIOBJ, LOGFONTW, SelectObject,
    },
    UI::{
        Controls::{
            CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW,
            CDRF_SKIPDEFAULT, LVIR_BOUNDS, LVM_GETITEMRECT, NMLVCUSTOMDRAW,
        },
        WindowsAndMessaging::WM_GETFONT,
    },
};

use super::{
    controls::{Ui, send},
    list, theme,
};

/// Trả lời cho Windows ở từng bước vẽ danh sách.
pub fn draw(ui: Ui, lparam: LPARAM) -> Option<isize> {
    // SAFETY: NM_CUSTOMDRAW của danh sách luôn đi với NMLVCUSTOMDRAW.
    let info = unsafe { &(*(lparam.0 as *const NMLVCUSTOMDRAW)).nmcd };
    let answer = match info.dwDrawStage {
        CDDS_PREPAINT if list::has_headings() => CDRF_NOTIFYITEMDRAW,
        CDDS_ITEMPREPAINT => match list::heading(info.dwItemSpec) {
            Some(text) => {
                let mut area = RECT {
                    left: LVIR_BOUNDS as i32,
                    ..Default::default()
                };
                let row = info.dwItemSpec;
                send(ui.list, LVM_GETITEMRECT, row, &raw mut area as isize);
                paint(ui, info.hdc, area, &text);
                CDRF_SKIPDEFAULT
            }
            None => CDRF_DODEFAULT,
        },
        _ => CDRF_DODEFAULT,
    };
    Some(answer as isize)
}

/// Phông của danh sách, đậm hơn.
fn bold(ui: Ui) -> HFONT {
    let font = send(ui.list, WM_GETFONT, 0, 0);
    let mut shape = LOGFONTW::default();
    // SAFETY: `shape` là biến cục bộ, cỡ truyền đúng; phông do control giữ.
    unsafe {
        GetObjectW(
            HGDIOBJ(font as *mut _),
            size_of::<LOGFONTW>() as i32,
            Some((&raw mut shape).cast()),
        );
        shape.lfWeight = FW_SEMIBOLD.0 as i32;
        CreateFontIndirectW(&shape)
    }
}

fn paint(ui: Ui, dc: windows::Win32::Graphics::Gdi::HDC, area: RECT, text: &str) {
    let [_, faint, back] = theme::content_colors();
    theme::fill(dc, &area, back);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let mut place = RECT {
        left: area.left + ui.scale(6),
        ..area
    };
    let font = bold(ui);
    let mut size = RECT::default();
    // SAFETY: DC đang dùng để vẽ dòng này; phông tạo ở trên, trả lại sau khi vẽ. DT_CALCRECT chỉ đo.
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0));
        DrawTextW(
            dc,
            &mut wide,
            &mut size,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        theme::write(
            dc,
            &wide,
            place,
            theme::heading_color(),
            DT_LEFT | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(font.0));
    }
    // Vạch mảnh từ chữ tới hết dòng.
    let middle = (area.top + area.bottom) / 2;
    place.left += size.right + ui.scale(8);
    place.right -= ui.scale(8);
    (place.top, place.bottom) = (middle, middle + 1);
    if place.left < place.right {
        theme::fill(dc, &place, faint);
    }
}
