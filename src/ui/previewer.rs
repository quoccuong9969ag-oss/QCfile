//! Lấy nội dung cho khung xem trước, trên một luồng riêng.
//!
//! PDF, Word, Excel do bộ xem trước của phần mềm đã cài vẽ, như khung xem trước của File Explorer.
//! Windows chạy bộ đó ở tiến trình khác, nên nó treo hay sập thì QCfile vẫn chạy. Không có bộ xem trước
//! thì hiện phần chữ bên trong file.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, CLSIDFromString, COINIT_APARTMENTTHREADED, CoCreateInstance,
                CoInitializeEx, STGM_READ,
            },
            Threading::GetCurrentThreadId,
        },
        UI::{
            Shell::{
                ASSOCF_NOTRUNCATE, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW, IPreviewHandler,
                IPreviewHandlerVisuals,
                PropertiesSystem::{IInitializeWithFile, IInitializeWithStream},
                SHCreateMemStream, SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
            },
            WindowsAndMessaging::{
                DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
                TranslateMessage, WM_APP, WM_NULL,
            },
        },
    },
    core::{HSTRING, IUnknown, Interface, PWSTR, w},
};

use super::{Event, theme, thumbs, worker::Mailbox};
use crate::{
    list::content,
    model::{entry::Entry, view::Type},
};

/// Nội dung đã lấy được.
pub enum Loaded {
    /// Hình, ngang và dọc. `note` là lời ghi thêm ở dưới.
    Picture(thumbs::Picture, i32, i32),
    Text(String),
    /// Bộ xem trước đã vẽ vào cửa sổ dành cho nó. `true` là nó đang giữ file.
    Hosted(bool),
    Nothing(String),
}

/// Một lần xin xem trước.
#[derive(Clone)]
pub struct Ask {
    pub run: u64,
    pub path: PathBuf,
    pub entry: Entry,
    /// Cửa sổ dành cho bộ xem trước, và cạnh của hình cần lấy.
    pub host: isize,
    pub pixels: i32,
    pub is_dark: bool,
}

#[derive(Default)]
struct Order {
    /// `Some(None)` là bỏ cái đang xem.
    ask: Option<Option<Ask>>,
    size: (i32, i32),
    /// Đang làm từ lúc nào.
    since: Option<Instant>,
}

pub struct Previewer {
    order: Arc<Mutex<Order>>,
    thread: u32,
}

impl Previewer {
    pub fn start(mail: &Mailbox) -> Option<Self> {
        let order = Arc::<Mutex<Order>>::default();
        let (ready, started) = mpsc::channel();
        let (mail, shared) = (mail.clone(), order.clone());
        thread::Builder::new()
            .name("xem-truoc".into())
            .spawn(move || work(&mail, &shared, &ready))
            .ok()?;
        let thread = started.recv().ok()?;
        Some(Self { order, thread })
    }

    fn wake(&self) {
        // SAFETY: luồng đã tạo hàng đợi tin trước khi `start` trả về; luồng đã hết thì chỉ báo lỗi.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_NULL, WPARAM(0), LPARAM(0)) };
    }
    pub fn ask(&self, ask: Option<Ask>) {
        if let Ok(mut order) = self.order.lock() {
            order.ask = Some(ask);
        }
        self.wake();
    }
    pub fn resize(&self, size: (i32, i32)) {
        if let Ok(mut order) = self.order.lock() {
            order.size = size;
        }
        self.wake();
    }
    /// Kẹt quá lâu ở một file: nên bỏ luồng này, mở luồng khác.
    pub fn is_stuck(&self) -> bool {
        const PATIENCE: Duration = Duration::from_secs(8);
        self.order
            .lock()
            .is_ok_and(|order| order.since.is_some_and(|since| since.elapsed() > PATIENCE))
    }
}

fn work(mail: &Mailbox, shared: &Mutex<Order>, ready: &mpsc::Sender<u32>) {
    /// Chờ người dùng dừng ở một file rồi mới mở nó.
    const PAUSE: Duration = Duration::from_millis(120);
    let mut message = MSG::default();
    // SAFETY: tạo hàng đợi tin và bật COM cho luồng này; luồng sống tới khi app thoát.
    unsafe {
        let _ = PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mut hosted: Option<Hosted> = None;
    loop {
        // SAFETY: `message` là biến cục bộ. Luồng STA phải nhận tin của Windows.
        unsafe {
            if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                return;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let take = || {
            let mut order = shared.lock().ok()?;
            Some((order.ask.take(), order.size))
        };
        let Some((asked, size)) = take() else {
            return;
        };
        let Some(mut asked) = asked else {
            if let Some(hosted) = &mut hosted {
                hosted.resize(size);
            }
            continue;
        };
        hosted = None;
        // Lướt qua nhiều file thì chỉ mở file cuối.
        while asked.is_some() {
            thread::sleep(PAUSE);
            match take() {
                Some((Some(newer), _)) => asked = newer,
                _ => break,
            }
        }
        let Some(ask) = asked else {
            continue;
        };
        let busy = |since| {
            if let Ok(mut order) = shared.lock() {
                order.since = since;
            }
        };
        busy(Some(Instant::now()));
        let (loaded, made) = load(&ask, size);
        busy(None);
        hosted = made;
        mail.send(Event::Preview {
            run: ask.run,
            loaded,
        });
    }
}

fn load(ask: &Ask, size: (i32, i32)) -> (Loaded, Option<Hosted>) {
    /// Chỉ hiện phần đầu của file chữ.
    const TEXT: u64 = 256 << 10;
    let (path, entry) = (&*ask.path, &ask.entry);
    if entry.is_cloud() {
        let note = "File còn trên mạng, chưa tải về máy nên không xem trước.";
        return (Loaded::Nothing(note.into()), None);
    }
    let picture = |flags| {
        let picture = thumbs::fetch(path, ask.pixels, flags)?;
        let (picture, wide, high) = thumbs::clean(&picture)?;
        Some(Loaded::Picture(picture, wide, high))
    };
    let icon = || {
        picture(SIIGBF_RESIZETOFIT)
            .unwrap_or_else(|| Loaded::Nothing("Không xem trước được loại file này.".into()))
    };
    if entry.is_dir() {
        return (icon(), None);
    }
    if Type::Picture.fits(entry) || Type::Video.fits(entry) {
        let shown = picture(SIIGBF_THUMBNAILONLY);
        return (shown.unwrap_or_else(icon), None);
    }
    let extension = entry.extension();
    let is_document = content::is_document(&extension);
    if !is_document && let Some((text, is_whole)) = content::beginning(path, TEXT) {
        return (Loaded::Text(shown_text(text, is_whole)), None);
    }
    // File tải từ mạng: như File Explorer, không đưa cho bộ xem trước vì nó có thể tự nối mạng.
    let is_foreign = is_from_internet(path);
    if !is_foreign && let Some(hosted) = Hosted::open(ask, &extension, size) {
        return (Loaded::Hosted(hosted.holds_file), Some(hosted));
    }
    if is_document
        && let Ok(Some(text)) = content::text(path, &extension, TEXT)
        && !text.trim().is_empty()
    {
        let is_whole = text.len() as u64 <= TEXT;
        let start: String = text.chars().take(TEXT as usize).collect();
        return (Loaded::Text(shown_text(start, is_whole)), None);
    }
    (icon(), None)
}

/// Ô chữ của Windows cần xuống dòng kiểu `\r\n` và không nhận ký tự 0.
fn shown_text(text: String, is_whole: bool) -> String {
    let mut text = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', " ")
        .replace('\n', "\r\n");
    if !is_whole {
        text += "\r\n\r\n... Chỉ hiện phần đầu của file.";
    }
    text
}

/// Trình duyệt đánh dấu file tải về bằng một luồng dữ liệu phụ.
fn is_from_internet(path: &Path) -> bool {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    fs::read_to_string(mark)
        .is_ok_and(|text| text.contains("ZoneId=3") || text.contains("ZoneId=4"))
}

/// Bộ xem trước đang mở một file.
struct Hosted {
    handler: IPreviewHandler,
    holds_file: bool,
}

impl Hosted {
    fn open(ask: &Ask, extension: &str, (width, height): (i32, i32)) -> Option<Self> {
        /// File lớn hơn thì không đọc hết vào bộ nhớ.
        const LARGEST: u64 = 100 << 20;
        let mut name = [0u16; 64];
        let mut length = name.len() as u32;
        let area = RECT {
            right: width,
            bottom: height,
            ..Default::default()
        };
        // SAFETY: mọi chuỗi và bộ đệm sống tới hết lời gọi; cửa sổ dành cho bộ xem trước sống tới khi
        // app thoát. `CLSCTX_LOCAL_SERVER` bắt Windows chạy bộ xem trước ở tiến trình khác.
        unsafe {
            AssocQueryStringW(
                ASSOCF_NOTRUNCATE,
                ASSOCSTR_SHELLEXTENSION,
                &HSTRING::from(format!(".{extension}")),
                w!("{8895b1c6-b41f-4c1c-a562-0d564250836f}"),
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
            )
            .ok()
            .ok()?;
            let id = CLSIDFromString(PWSTR(name.as_mut_ptr())).ok()?;
            let handler: IPreviewHandler =
                CoCreateInstance(&id, None::<&IUnknown>, CLSCTX_LOCAL_SERVER).ok()?;
            let mut holds_file = false;
            if let Ok(start) = handler.cast::<IInitializeWithStream>() {
                // Đọc vào bộ nhớ, để đang xem trước vẫn đổi tên, chuyển, xóa được file.
                if ask.entry.size > LARGEST {
                    return None;
                }
                let bytes = fs::read(&ask.path).ok()?;
                let stream = SHCreateMemStream(Some(&bytes))?;
                start.Initialize(&stream, STGM_READ.0).ok()?;
            } else {
                let start = handler.cast::<IInitializeWithFile>().ok()?;
                let path = HSTRING::from(ask.path.as_os_str());
                start.Initialize(&path, STGM_READ.0).ok()?;
                holds_file = true;
            }
            let hosted = Self {
                handler,
                holds_file,
            };
            if ask.is_dark
                && let Ok(look) = hosted.handler.cast::<IPreviewHandlerVisuals>()
            {
                let [text, _, back] = theme::DARK_CONTENT;
                let _ = look.SetBackgroundColor(back);
                let _ = look.SetTextColor(text);
            }
            hosted
                .handler
                .SetWindow(HWND(ask.host as *mut _), &area)
                .ok()?;
            hosted.handler.DoPreview().ok()?;
            // Có bộ chỉ nhận cỡ sau khi đã vẽ.
            let _ = hosted.handler.SetRect(&area);
            Some(hosted)
        }
    }

    fn resize(&mut self, (width, height): (i32, i32)) {
        let area = RECT {
            right: width,
            bottom: height,
            ..Default::default()
        };
        // SAFETY: đối tượng còn sống, `area` là biến cục bộ.
        let _ = unsafe { self.handler.SetRect(&area) };
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        // SAFETY: đối tượng còn sống; nhả file và đóng cửa sổ của nó.
        let _ = unsafe { self.handler.Unload() };
    }
}
