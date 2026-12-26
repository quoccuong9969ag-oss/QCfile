//! Kéo khe giữa các phần để đổi độ rộng của cột trái và khung xem trước.

use std::cell::Cell;

use windows::Win32::{
    Foundation::{LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
        WindowsAndMessaging::{
            GetClientRect, GetCursorPos, HTCLIENT, IDC_SIZEWE, LoadCursorW, SetCursor,
            WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETCURSOR,
        },
    },
};

use super::{controls::Ui, with};
use crate::model::settings::SIDE_WIDTHS;

#[derive(Clone, Copy, PartialEq)]
enum Edge {
    Side,
    Preview,
}

thread_local! {
    static DRAGGED: Cell<Option<Edge>> = const { Cell::new(None) };
}

fn width(ui: Ui) -> i32 {
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ; cửa sổ của luồng này.
    let _ = unsafe { GetClientRect(ui.window, &mut area) };
    area.right
}

/// Khe ở vị trí `x`. Chuột chỉ tới cửa sổ chính khi nó không nằm trên control nào.
fn edge_at(ui: Ui, at: POINT) -> Option<Edge> {
    let mut top = RECT::default();
    // SAFETY: các biến cục bộ; control còn sống.
    let y = unsafe {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let _ = GetWindowRect(ui.places, &mut top);
        let mut corner = POINT {
            x: top.left,
            y: top.top,
        };
        let _ = ScreenToClient(ui.window, &mut corner);
        corner.y
    };
    if at.y < y || at.y > y + top.bottom - top.top {
        return None;
    }
    let [side, end] = ui.edges(width(ui));
    let near = |edge: i32| (edge..edge + ui.scale(8)).contains(&at.x);
    if near(side) {
        Some(Edge::Side)
    } else {
        (ui.preview_side > 0 && near(end)).then_some(Edge::Preview)
    }
}

/// Tin chuột của cửa sổ chính. `true` là đã xử lý.
pub fn mouse(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    let Some(ui) = with(|app| app.ui) else {
        return false;
    };
    let at = POINT {
        x: i32::from(lparam.0 as i16),
        y: i32::from((lparam.0 >> 16) as i16),
    };
    match message {
        WM_SETCURSOR => {
            if wparam.0 != ui.window.0 as usize || lparam.0 as u32 & 0xFFFF != HTCLIENT {
                return false;
            }
            let mut at = POINT::default();
            // SAFETY: `at` là biến cục bộ; con trỏ chuột có sẵn của Windows.
            unsafe {
                let _ = GetCursorPos(&mut at);
                let _ = ScreenToClient(ui.window, &mut at);
                if edge_at(ui, at).is_none() {
                    return false;
                }
                SetCursor(LoadCursorW(None, IDC_SIZEWE).ok());
            }
            true
        }
        WM_LBUTTONDOWN => {
            let edge = edge_at(ui, at);
            DRAGGED.set(edge);
            if edge.is_some() {
                // SAFETY: cửa sổ của luồng này; trả lại khi nhả chuột.
                unsafe { SetCapture(ui.window) };
            }
            edge.is_some()
        }
        WM_MOUSEMOVE => {
            let Some(edge) = DRAGGED.get() else {
                return false;
            };
            with(|app| {
                let within = |value: i32| value.clamp(*SIDE_WIDTHS.start(), *SIDE_WIDTHS.end());
                match edge {
                    Edge::Side => app.ui.side = within(ui.unscale(at.x)),
                    Edge::Preview => {
                        app.ui.preview_side = within(ui.unscale(width(ui) - at.x));
                    }
                }
                app.ui.layout();
            });
            true
        }
        WM_LBUTTONUP => {
            if DRAGGED.take().is_none() {
                return false;
            }
            // SAFETY: đi cặp với SetCapture ở trên.
            let _ = unsafe { ReleaseCapture() };
            true
        }
        WM_CAPTURECHANGED => {
            DRAGGED.take();
            false
        }
        _ => false,
    }
}
