//! Cửa sổ chính. Bản 0.1 chỉ có khung trống, chưa đọc hay sửa file nào.

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, COLOR_WINDOW, CreateFontIndirectW, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
            DeleteObject, DrawTextW, EndPaint, HBRUSH, InvalidateRect, PAINTSTRUCT, SelectObject,
            SetBkMode, TRANSPARENT, UpdateWindow,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi},
            WindowsAndMessaging::{
                CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect,
                GetMessageW, GetSystemMetrics, HICON, IDC_ARROW, IMAGE_ICON, LR_SHARED,
                LoadCursorW, LoadImageW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, NONCLIENTMETRICSW,
                PostQuitMessage, RegisterClassExW, SM_CXICON, SM_CXSMICON, SPI_GETNONCLIENTMETRICS,
                SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SYSTEM_METRICS_INDEX,
                SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_DESTROY,
                WM_DPICHANGED, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
            },
        },
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

const CLASS_NAME: PCWSTR = w!("QCfileWindow");
const TITLE: PCWSTR = w!("QCfile");
const TEXT: &str = concat!(
    "QCfile ",
    env!("CARGO_PKG_VERSION"),
    ": bản nền móng, chưa xem hay sửa được file."
);
const WIDTH: i32 = 960;
const HEIGHT: i32 = 600;

/// Mở cửa sổ chính và chạy tới khi người dùng đóng.
pub fn run() -> Result<()> {
    // SAFETY: con trỏ truyền vào là chuỗi tĩnh hoặc biến cục bộ còn sống khi gọi;
    // `window_proc` có đúng chữ ký mà Windows yêu cầu.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: app_icon(instance, SM_CXICON),
            hIconSm: app_icon(instance, SM_CXSMICON),
            // Theo tài liệu của WNDCLASSEXW: màu hệ thống phải cộng thêm 1.
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as usize as *mut _),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            TITLE,
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            None,
            None,
            Some(instance),
            None,
        )?;
        let dpi = GetDpiForWindow(window) as i32;
        SetWindowPos(
            window,
            None,
            0,
            0,
            WIDTH * dpi / 96,
            HEIGHT * dpi / 96,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )?;
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = UpdateWindow(window);
    }
    message_loop()
}

pub fn show_error(text: &str) {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | MB_ICONERROR);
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

fn message_loop() -> Result<()> {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` là biến cục bộ hợp lệ trong suốt vòng lặp.
        unsafe {
            match GetMessageW(&mut message, None, 0, 0).0 {
                -1 => return Err(Error::from_thread()),
                0 => return Ok(()),
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(window);
            LRESULT(0)
        }
        WM_SIZE => {
            // SAFETY: `window` là cửa sổ đang nhận thông điệp.
            let _ = unsafe { InvalidateRect(Some(window), None, true) };
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // SAFETY: theo tài liệu WM_DPICHANGED, `lparam` trỏ tới RECT hợp lệ khi xử lý thông điệp.
            unsafe {
                let area = *(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    window,
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: gọi trên luồng giao diện.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: chuyển nguyên tham số Windows đưa.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn paint(window: HWND) {
    let mut text: Vec<u16> = TEXT.encode_utf16().collect();
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    let mut state = PAINTSTRUCT::default();
    let mut area = RECT::default();
    // SAFETY: mọi con trỏ là biến cục bộ còn sống; phông được trả về DC trước khi xóa.
    unsafe {
        let dc = BeginPaint(window, &mut state);
        let _ = GetClientRect(window, &mut area);
        let _ = SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some((&raw mut metrics).cast()),
            0,
            GetDpiForWindow(window),
        );
        let font = CreateFontIndirectW(&metrics.lfMessageFont);
        let old = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(window, &state);
    }
}
