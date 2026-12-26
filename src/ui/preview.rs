//! Khung xem trước bên phải: hình, chữ, hoặc nội dung do bộ xem trước vẽ, kèm vài chi tiết của file.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, AlphaBlend, BLENDFUNCTION, BeginPaint, CreateCompatibleDC,
            DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS, DeleteDC, EndPaint, HALFTONE, HDC,
            HGDIOBJ, InvalidateRect, PAINTSTRUCT, SelectObject, SetStretchBltMode,
        },
        UI::{
            Controls::{EM_SETLIMITTEXT, WC_EDITW, WC_STATICW},
            WindowsAndMessaging::{
                CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, ES_AUTOVSCROLL,
                ES_MULTILINE, ES_READONLY, GetClientRect, HMENU, IDC_ARROW, LoadCursorW,
                MoveWindow, RegisterClassExW, SW_HIDE, SW_SHOW, SendMessageW, SetWindowTextW,
                ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CTLCOLORSTATIC, WM_ERASEBKGND,
                WM_GETFONT, WM_PAINT, WM_SETFONT, WM_SIZE, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN,
                WS_CLIPSIBLINGS, WS_VSCROLL,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{
    controls::send,
    list,
    previewer::{Ask, Loaded, Previewer},
    theme, thumbs, with,
    worker::Mailbox,
};
use crate::{
    model::{entry::Entry, format},
    win::date,
};

pub const CLASS: PCWSTR = w!("QCfilePreview");
/// Cạnh dài nhất của hình lấy về.
const LARGEST: i32 = 1600;

#[derive(Default)]
enum Shown {
    /// Lời nhắn ở giữa khung.
    #[default]
    Nothing,
    Note(String),
    Picture(thumbs::Picture, i32, i32),
    Text,
    Hosted(bool),
}

#[derive(Default)]
struct Pane {
    window: HWND,
    /// Ô chữ, và cửa sổ dành cho bộ xem trước.
    text: HWND,
    host: HWND,
    run: u64,
    /// File đang xem, để biết khi nào phải lấy lại.
    key: Option<(PathBuf, u64, u64)>,
    lines: Vec<String>,
    shown: Shown,
    previewer: Option<Previewer>,
    mail: Option<Mailbox>,
}

thread_local! {
    // Không gửi tin nào tới cửa sổ trong lúc đang mượn, vì khung có thể phải vẽ lại ngay.
    static PANE: RefCell<Pane> = RefCell::new(Pane::default());
}

fn pane<T>(action: impl FnOnce(&mut Pane) -> T) -> Option<T> {
    PANE.with(|pane| Some(action(&mut *pane.try_borrow_mut().ok()?)))
}

pub fn register(instance: HINSTANCE) {
    // SAFETY: con trỏ là chuỗi tĩnh hoặc biến cục bộ; hàm có đúng chữ ký.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
}

/// Tạo hai cửa sổ bên trong khung.
pub fn prepare(window: HWND, instance: HINSTANCE) {
    let make = |class: PCWSTR, style: WINDOW_STYLE, id: usize| {
        // SAFETY: tên lớp là chuỗi tĩnh; `window` là khung vừa tạo.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!(""),
                WS_CHILD | WS_CLIPSIBLINGS | style,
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
        .unwrap_or_default()
    };
    let reading = ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL;
    let text = make(WC_EDITW, WS_VSCROLL | WINDOW_STYLE(reading as u32), 1);
    let host = make(WC_STATICW, WS_CLIPCHILDREN, 2);
    send(text, EM_SETLIMITTEXT, 0, 0);
    pane(|pane| (pane.window, pane.text, pane.host) = (window, text, host));
}

pub fn start(mail: &Mailbox) {
    pane(|pane| pane.mail = Some(mail.clone()));
}

/// App sắp thoát: nhả file đang xem.
pub fn stop() {
    ask(None);
}

/// Bật hoặc tắt khung.
pub fn toggle() {
    with(|app| {
        app.settings.preview = !app.settings.preview;
        if app.ui.preview_side > 0 {
            app.settings.preview_width = app.ui.preview_side;
        }
        app.ui.preview_side = app.settings.preview_side();
        app.ui.layout();
        app.ui.focus_list();
    });
    follow();
}

fn ask(ask: Option<Ask>) {
    pane(|pane| {
        if ask.is_some() && pane.previewer.as_ref().is_none_or(Previewer::is_stuck) {
            // Luồng cũ kẹt ở một file hỏng: để mặc nó, dùng luồng mới.
            pane.previewer = pane.mail.as_ref().and_then(Previewer::start);
            let size = content_size(pane.window);
            if let Some(previewer) = &pane.previewer {
                previewer.resize(size);
            }
        }
        if let Some(previewer) = &pane.previewer {
            previewer.ask(ask);
        }
    });
}

/// Lựa chọn trong danh sách đã đổi: xem file khác.
pub fn follow() {
    let Some((ui, is_open)) = with(|app| (app.ui, app.settings.preview)) else {
        return;
    };
    if !is_open {
        if pane(|pane| pane.key.take()).flatten().is_some() {
            show(Shown::Nothing, Vec::new());
            ask(None);
        }
        return;
    }
    let (_, chosen, ..) = list::totals(ui);
    let one = if chosen == 1 {
        list::selected(ui).pop()
    } else {
        None
    };
    let Some((target, entry)) = one else {
        let note = match chosen {
            0 => "Chọn một file để xem trước.".to_owned(),
            count => format!("Đang chọn {} mục.", format::count(count as u64)),
        };
        pane(|pane| (pane.key, pane.run) = (None, pane.run + 1));
        ask(None);
        return show(Shown::Note(note), Vec::new());
    };
    let key = (target.path.clone(), entry.modified, entry.size);
    let Some(Some((run, host))) = pane(|pane| {
        (pane.key.as_ref() != Some(&key)).then(|| {
            pane.key = Some(key);
            pane.run += 1;
            (pane.run, pane.host)
        })
    }) else {
        return;
    };
    show(Shown::Nothing, describe(&target.path, &entry));
    let (width, height) = content_size(ui.preview);
    ask(Some(Ask {
        run,
        path: target.path,
        entry,
        host: host.0 as isize,
        pixels: width.max(height).clamp(96, LARGEST),
        is_dark: theme::is_dark(),
    }));
}

/// Nhả file đang xem trước khi sửa nó, nếu bộ xem trước đang giữ.
pub fn let_go() {
    let holds = pane(|pane| {
        let holds = matches!(pane.shown, Shown::Hosted(true));
        if holds {
            pane.key = None;
            pane.run += 1;
        }
        holds
    });
    if holds == Some(true) {
        ask(None);
        show(Shown::Nothing, Vec::new());
    }
}

pub fn loaded(run: u64, loaded: Loaded) {
    if pane(|pane| pane.run) != Some(run) {
        return;
    }
    let shown = match loaded {
        Loaded::Picture(picture, wide, high) => Shown::Picture(picture, wide, high),
        Loaded::Hosted(holds) => Shown::Hosted(holds),
        Loaded::Nothing(note) => Shown::Note(note),
        Loaded::Text(text) => {
            if let Some(control) = pane(|pane| pane.text) {
                // SAFETY: chuỗi sống tới hết câu lệnh.
                let _ = unsafe { SetWindowTextW(control, &HSTRING::from(text)) };
            }
            Shown::Text
        }
    };
    let lines = pane(|pane| std::mem::take(&mut pane.lines)).unwrap_or_default();
    show(shown, lines);
}

fn describe(path: &Path, entry: &Entry) -> Vec<String> {
    let mut lines = vec![entry.title(), entry.kind()];
    if !entry.is_dir() {
        lines[1] += &format!(", {}", format::size(entry.size));
    }
    if entry.modified != 0 {
        lines.push(format!("Sửa {}", date(entry.modified)));
    }
    if entry.created != 0 {
        lines.push(format!("Tạo {}", date(entry.created)));
    }
    if !entry.place().is_empty() {
        let folder = path.parent().unwrap_or(path);
        lines.push(folder.display().to_string());
    }
    lines
}

fn show(shown: Shown, lines: Vec<String>) {
    let state = pane(|pane| {
        // Hình cũ được trả lại ở cuối hàm, sau khi hết mượn.
        let old = std::mem::replace(&mut pane.shown, shown);
        pane.lines = lines;
        let is_text = matches!(pane.shown, Shown::Text);
        let is_hosted = matches!(pane.shown, Shown::Hosted(_));
        (old, pane.window, pane.text, pane.host, is_text, is_hosted)
    });
    let Some((_old, window, text, host, is_text, is_hosted)) = state else {
        return;
    };
    arrange(window);
    let state = |on: bool| if on { SW_SHOW } else { SW_HIDE };
    // SAFETY: các cửa sổ của luồng này còn sống.
    unsafe {
        let _ = ShowWindow(text, state(is_text));
        let _ = ShowWindow(host, state(is_hosted));
        let _ = InvalidateRect(Some(window), None, true);
    }
}

fn client(window: HWND) -> RECT {
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(window, &mut area) };
    area
}

fn line_height(window: HWND) -> i32 {
    // SAFETY: hàm không có điều kiện gì; lỗi thì trả về 0.
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(window) } as i32;
    20 * dpi.max(48) / 96
}

/// Phần dành cho nội dung, phía trên các dòng chi tiết. Luôn chừa đủ năm dòng để nội dung không nhảy
/// chỗ khi đổi file.
fn content_size(window: HWND) -> (i32, i32) {
    let area = client(window);
    let lines = line_height(window) * 5 + 12;
    (area.right, (area.bottom - lines).max(0))
}

fn arrange(window: HWND) {
    let Some((text, host)) = pane(|pane| (pane.text, pane.host)) else {
        return;
    };
    let (width, height) = content_size(window);
    for control in [text, host] {
        // SAFETY: các cửa sổ của luồng này còn sống.
        let _ = unsafe { MoveWindow(control, 0, 0, width, height, true) };
    }
}

extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_SIZE => {
            arrange(window);
            pane(|pane| {
                if let Some(previewer) = &pane.previewer {
                    previewer.resize(content_size(window));
                }
            });
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLORSTATIC => return LRESULT(theme::content_color(wparam)),
        // Chữ của ô chữ và của các dòng chi tiết.
        WM_SETFONT => {
            pane(|pane| (pane.text, pane.window)).inspect(|(text, _)| {
                send(*text, WM_SETFONT, wparam.0, lparam.0);
            });
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: đi cặp BeginPaint và EndPaint trong lúc xử lý WM_PAINT.
            unsafe {
                let dc = BeginPaint(window, &mut paint);
                draw(window, dc);
                let _ = EndPaint(window, &paint);
            }
        }
        // SAFETY: chuyển nguyên thông điệp cho Windows.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn draw(window: HWND, dc: HDC) {
    let [text, faint, back] = theme::content_colors();
    let area = client(window);
    let (width, height) = content_size(window);
    let list = with(|app| app.ui.list).unwrap_or_default();
    // SAFETY: phông do danh sách giữ, sống lâu hơn lần vẽ này; trả lại phông cũ trước khi xong.
    let old = unsafe {
        let font = SendMessageW(list, WM_GETFONT, None, None);
        SelectObject(dc, HGDIOBJ(font.0 as *mut _))
    };
    pane(|pane| {
        let covered = matches!(pane.shown, Shown::Text | Shown::Hosted(_));
        let mut free = area;
        if covered {
            free.top = height;
        }
        theme::fill(dc, &free, back);
        let middle = RECT {
            left: 8,
            top: 0,
            right: width - 8,
            bottom: height,
        };
        match &pane.shown {
            Shown::Note(note) => {
                let note: Vec<u16> = note.encode_utf16().collect();
                theme::write(dc, &note, middle, faint, DT_CENTER | DT_NOPREFIX);
            }
            Shown::Picture(picture, wide, high) => {
                draw_picture(dc, picture, (*wide, *high), (width, height));
            }
            _ => {}
        }
        let step = line_height(window);
        for (index, line) in pane.lines.iter().enumerate() {
            let top = height + 6 + step * index as i32;
            let place = RECT {
                left: 8,
                top,
                right: area.right - 8,
                bottom: top + step,
            };
            let line: Vec<u16> = line.encode_utf16().collect();
            let color = if index == 0 { text } else { faint };
            theme::write(
                dc,
                &line,
                place,
                color,
                DT_LEFT | DT_NOPREFIX | DT_PATH_ELLIPSIS,
            );
        }
    });
    // SAFETY: trả lại phông cũ của DC.
    unsafe { SelectObject(dc, old) };
}

/// Hình ở giữa khung, thu nhỏ cho vừa, không phóng to.
fn draw_picture(
    dc: HDC,
    picture: &thumbs::Picture,
    (wide, high): (i32, i32),
    (width, height): (i32, i32),
) {
    let room = (f64::from(width - 16), f64::from(height - 16));
    let scale = (room.0 / f64::from(wide))
        .min(room.1 / f64::from(high))
        .min(1.0);
    if scale <= 0.0 {
        return;
    }
    let size = |value: i32| ((f64::from(value) * scale) as i32).max(1);
    let (to_wide, to_high) = (size(wide), size(high));
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
        ..Default::default()
    };
    // SAFETY: hình do khung giữ, đang không nằm trong DC nào khác; DC tạm hủy ngay sau khi vẽ.
    unsafe {
        let from = CreateCompatibleDC(Some(dc));
        let old = SelectObject(from, HGDIOBJ(picture.handle().0));
        SetStretchBltMode(dc, HALFTONE);
        let _ = AlphaBlend(
            dc,
            (width - to_wide) / 2,
            (height - to_high) / 2,
            to_wide,
            to_high,
            from,
            0,
            0,
            wide,
            high,
            blend,
        );
        SelectObject(from, old);
        let _ = DeleteDC(from);
    }
}
