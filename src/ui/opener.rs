//! Windows nhờ mở một thư mục (`qcfile.exe --mo "đường dẫn"`), ghi trong registry bởi
//! `cai-dat/Thay Explorer.cmd`. Tiến trình này giao thư mục cho cửa sổ chính rồi nán lại vài giây.
//!
//! Lý do nán lại: nút "Hiện trong thư mục" của app khác gọi `SHOpenFolderAndSelectItems`. Hàm đó mở
//! thư mục, chờ một cửa sổ kiểu Explorer ghi tên vào `IShellWindows`, rồi bảo cửa sổ ấy chọn file.
//! Ở đây một cửa sổ ẩn ghi tên thay, nghe lời chọn và chuyển cho cửa sổ chính. Cách làm học từ
//! app Files (giấy phép MIT): https://github.com/files-community/Files

use std::{
    cell::{Cell, RefCell},
    env,
    path::{Path, PathBuf},
    process,
    ptr::null_mut,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{
            DISP_E_MEMBERNOTFOUND, DISP_E_UNKNOWNNAME, E_NOINTERFACE, E_NOTIMPL, E_POINTER, HWND,
            LPARAM, RECT, SHANDLE_PTR, VARIANT_BOOL,
        },
        System::{
            Com::{
                CLSCTX_ALL, CoCreateInstance, DISPATCH_FLAGS, DISPPARAMS, EXCEPINFO, IDispatch,
                IDispatch_Impl, IServiceProvider, IServiceProvider_Impl, ITypeInfo,
            },
            Ole::{IOleWindow_Impl, OleInitialize},
            Threading::GetCurrentThreadId,
            Variant::{InitVariantFromBuffer, VARIANT},
        },
        UI::{
            Controls::LPFNSVADDPROPSHEETPAGE,
            Shell::{
                _SVGIO, Common::ITEMIDLIST, FOLDERSETTINGS, ILCombine, ILFindLastID, ILFree,
                ILGetSize, IShellBrowser, IShellItem, IShellView, IShellView_Impl, IShellWindows,
                IWebBrowser_Impl, IWebBrowserApp, IWebBrowserApp_Impl, SHCreateItemFromIDList,
                SHParseDisplayName, SVSI_SELECT, SWC_BROWSER, ShellWindows,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE,
                PeekMessageW, QS_ALLINPUT, TranslateMessage, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_POPUP,
            },
        },
    },
    core::{BOOL, BSTR, GUID, HRESULT, HSTRING, Interface, Ref, Result, implement, w},
};

use windows_core::IUnknownImpl;

use super::{asked_path, send_to_window};
use crate::{model::place, win::item_path};

pub const SWITCH: &str = "--mo";

/// Nghe lời chọn file lâu nhất chừng này.
const PATIENCE: Duration = Duration::from_secs(5);
/// Chọn nhiều file là nhiều lời gọi liền nhau: chờ yên chừng này rồi mới chuyển đi.
const QUIET: Duration = Duration::from_millis(150);

thread_local! {
    // Đối tượng COM không được giữ dữ liệu của riêng một luồng, nên để ở đây.
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(null_mut())) };
    static FOLDER: RefCell<Option<Id>> = const { RefCell::new(None) };
    static CHOSEN: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    /// Lúc nhận mục cuối.
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn run() -> Result<()> {
    let path = env::args_os().nth(2).and_then(|text| asked_path(&text));
    // SAFETY: bật COM kiểu STA cho luồng này, giữ tới khi tiến trình thoát.
    let _ = unsafe { OleInitialize(None) };
    // Ghi tên trước khi mở, vì app kia chỉ chờ có hạn. Không ghi được thì vẫn mở thư mục như thường.
    let listener = path
        .as_deref()
        .filter(|path| !place::is_virtual(path))
        .and_then(|path| Listener::start(path).ok());
    if !send_to_window(1, path.iter().map(PathBuf::as_path)) {
        let mut main = process::Command::new(env::current_exe()?);
        main.args(&path).spawn()?;
    }
    let (Some(listener), Some(folder)) = (listener, path) else {
        return Ok(());
    };
    let items = listener.wait();
    if items.is_empty() {
        return Ok(());
    }
    // Đi theo thư mục đã mở, để không lệch cách viết đường dẫn.
    let items: Vec<PathBuf> = items
        .iter()
        .filter_map(|item| Some(folder.join(item.file_name()?)))
        .collect();
    // Cửa sổ chính vừa được gọi có thể chưa hiện.
    let start = Instant::now();
    while !send_to_window(2, items.iter().map(PathBuf::as_path)) && start.elapsed() < PATIENCE {
        pump(Duration::from_millis(50));
    }
    Ok(())
}

/// Xử lý thông điệp trong chừng ấy thời gian; lời gọi từ app khác cũng tới bằng đường này.
fn pump(time: Duration) {
    let end = Instant::now() + time;
    let mut message = MSG::default();
    loop {
        // SAFETY: vòng nhận tin thường, `message` là biến cục bộ.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            MsgWaitForMultipleObjects(None, false, left.as_millis() as u32 + 1, QS_ALLINPUT);
        }
    }
}

/// Mã của Windows cho thư mục đang mở, tự trả lại bộ nhớ.
struct Id(*mut ITEMIDLIST);

impl Drop for Id {
    fn drop(&mut self) {
        // SAFETY: Windows cấp, trả lại đúng một lần.
        unsafe { ILFree(Some(self.0)) };
    }
}

struct Listener {
    windows: IShellWindows,
    cookies: Vec<i32>,
}

impl Listener {
    fn start(folder: &Path) -> Result<Self> {
        // SAFETY: mọi chuỗi và con trỏ sống tới hết lời gọi dùng tới chúng; COM đã bật.
        unsafe {
            let mut id = null_mut();
            SHParseDisplayName(&HSTRING::from(folder.as_os_str()), None, &mut id, 0, None)?;
            let id = Id(id);
            let place = InitVariantFromBuffer(id.0.cast(), ILGetSize(Some(id.0)))?;
            // Lớp cửa sổ có sẵn của Windows; cửa sổ này không bao giờ hiện ra.
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("Static"),
                w!("QCfile"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?;
            WINDOW.set(window);
            FOLDER.set(Some(id));
            let view: IWebBrowserApp = View.into();
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let mut listener = Self {
                windows,
                cookies: Vec::new(),
            };
            let list = listener.windows.clone();
            let thread = GetCurrentThreadId() as i32;
            let pending = list.RegisterPending(thread, &place, &VARIANT::default(), SWC_BROWSER)?;
            listener.cookies.push(pending);
            let cookie = list.Register(&view, window.0 as isize as i32, SWC_BROWSER)?;
            // Hai lần ghi tên có thể nhập làm một.
            if cookie != pending {
                listener.cookies.push(cookie);
            }
            list.OnNavigate(cookie, &place)?;
            Ok(listener)
        }
    }

    fn wait(self) -> Vec<PathBuf> {
        let start = Instant::now();
        loop {
            pump(Duration::from_millis(30));
            match LAST.get() {
                Some(last) if last.elapsed() >= QUIET => break,
                None if start.elapsed() >= PATIENCE => break,
                _ => {}
            }
        }
        CHOSEN.take()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        for cookie in self.cookies.drain(..) {
            // SAFETY: số do lần ghi tên trả về, gỡ đúng một lần.
            let _ = unsafe { self.windows.Revoke(cookie) };
        }
    }
}

/// Đóng vai cửa sổ Explorer. Chỉ `SelectItem` làm việc thật; phần còn lại trả lời cho có.
#[implement(IWebBrowserApp, IServiceProvider, IShellView, Agile = false)]
struct View;

fn none<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}

impl IServiceProvider_Impl for View_Impl {
    fn QueryService(
        &self,
        _service: *const GUID,
        kind: *const GUID,
        out: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if kind.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        let me: IWebBrowserApp = self.to_interface();
        // SAFETY: hai con trỏ khác rỗng, do bên gọi giữ.
        unsafe { me.query(kind, out) }.ok()
    }
}

impl IOleWindow_Impl for View_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(WINDOW.get())
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        none()
    }
}

impl IShellView_Impl for View_Impl {
    fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT {
        E_NOTIMPL
    }
    fn EnableModeless(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn UIActivate(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn Refresh(&self) -> Result<()> {
        Ok(())
    }
    fn CreateViewWindow(
        &self,
        _: Ref<IShellView>,
        _: *const FOLDERSETTINGS,
        _: Ref<IShellBrowser>,
        _: *const RECT,
    ) -> Result<HWND> {
        none()
    }
    fn DestroyViewWindow(&self) -> Result<()> {
        Ok(())
    }
    fn GetCurrentInfo(&self) -> Result<FOLDERSETTINGS> {
        Ok(FOLDERSETTINGS::default())
    }
    fn AddPropertySheetPages(&self, _: u32, _: LPFNSVADDPROPSHEETPAGE, _: LPARAM) -> Result<()> {
        none()
    }
    fn SaveViewState(&self) -> Result<()> {
        Ok(())
    }
    fn SelectItem(&self, item: *const ITEMIDLIST, flags: u32) -> Result<()> {
        // Lời gọi không kèm "chọn" là để bỏ chọn hoặc chỉ cuộn tới.
        if item.is_null() || flags & SVSI_SELECT.0 as u32 == 0 {
            return Ok(());
        }
        // Chrome và Edge đưa mã đầy đủ tính từ màn hình nền, app khác đưa mã con: phần cuối của cả hai
        // đều là mã của file trong thư mục.
        // SAFETY: `item` là một mã hợp lệ, do bên gọi giữ tới hết lời gọi.
        let found: IShellItem = FOLDER.with_borrow(|folder| unsafe {
            let folder = folder.as_ref().ok_or(E_NOTIMPL)?;
            let full = Id(ILCombine(Some(folder.0), Some(ILFindLastID(item))));
            SHCreateItemFromIDList(full.0)
        })?;
        let path = item_path(&found);
        CHOSEN.with_borrow_mut(|chosen| chosen.push(path));
        LAST.set(Some(Instant::now()));
        Ok(())
    }
    fn GetItemObject(
        &self,
        _: &_SVGIO,
        _: *const GUID,
        out: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if !out.is_null() {
            // SAFETY: con trỏ khác rỗng, do bên gọi giữ.
            unsafe { *out = null_mut() };
        }
        Err(E_NOINTERFACE.into())
    }
}

impl IDispatch_Impl for View_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        none()
    }
    fn GetIDsOfNames(
        &self,
        _: *const GUID,
        _: *const windows::core::PCWSTR,
        _: u32,
        _: u32,
        _: *mut i32,
    ) -> Result<()> {
        Err(DISP_E_UNKNOWNNAME.into())
    }
    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> Result<()> {
        Err(DISP_E_MEMBERNOTFOUND.into())
    }
}

impl IWebBrowser_Impl for View_Impl {
    fn GoBack(&self) -> Result<()> {
        none()
    }
    fn GoForward(&self) -> Result<()> {
        none()
    }
    fn GoHome(&self) -> Result<()> {
        none()
    }
    fn GoSearch(&self) -> Result<()> {
        none()
    }
    fn Navigate(
        &self,
        _: &BSTR,
        _: *const VARIANT,
        _: *const VARIANT,
        _: *const VARIANT,
        _: *const VARIANT,
    ) -> Result<()> {
        none()
    }
    fn Refresh(&self) -> Result<()> {
        Ok(())
    }
    fn Refresh2(&self, _: *const VARIANT) -> Result<()> {
        Ok(())
    }
    fn Stop(&self) -> Result<()> {
        Ok(())
    }
    fn Application(&self) -> Result<IDispatch> {
        Ok(self.to_interface::<IWebBrowserApp>().into())
    }
    fn Parent(&self) -> Result<IDispatch> {
        Ok(self.to_interface::<IWebBrowserApp>().into())
    }
    fn Container(&self) -> Result<IDispatch> {
        Ok(self.to_interface::<IWebBrowserApp>().into())
    }
    fn Document(&self) -> Result<IDispatch> {
        Ok(self.to_interface::<IWebBrowserApp>().into())
    }
    fn TopLevelContainer(&self) -> Result<VARIANT_BOOL> {
        Ok(true.into())
    }
    fn Type(&self) -> Result<BSTR> {
        Ok("QCfile".into())
    }
    fn Left(&self) -> Result<i32> {
        Ok(0)
    }
    fn SetLeft(&self, _: i32) -> Result<()> {
        none()
    }
    fn Top(&self) -> Result<i32> {
        Ok(0)
    }
    fn SetTop(&self, _: i32) -> Result<()> {
        none()
    }
    fn Width(&self) -> Result<i32> {
        Ok(0)
    }
    fn SetWidth(&self, _: i32) -> Result<()> {
        none()
    }
    fn Height(&self) -> Result<i32> {
        Ok(0)
    }
    fn SetHeight(&self, _: i32) -> Result<()> {
        none()
    }
    fn LocationName(&self) -> Result<BSTR> {
        Ok(BSTR::new())
    }
    fn LocationURL(&self) -> Result<BSTR> {
        Ok(BSTR::new())
    }
    fn Busy(&self) -> Result<VARIANT_BOOL> {
        Ok(false.into())
    }
}

impl IWebBrowserApp_Impl for View_Impl {
    fn Quit(&self) -> Result<()> {
        Ok(())
    }
    fn ClientToWindow(&self, _: *mut i32, _: *mut i32) -> Result<()> {
        Ok(())
    }
    fn PutProperty(&self, _: &BSTR, _: &VARIANT) -> Result<()> {
        none()
    }
    fn GetProperty(&self, _: &BSTR) -> Result<VARIANT> {
        none()
    }
    fn Name(&self) -> Result<BSTR> {
        Ok("QCfile".into())
    }
    fn HWND(&self) -> Result<SHANDLE_PTR> {
        Ok(SHANDLE_PTR(WINDOW.get().0 as isize))
    }
    fn FullName(&self) -> Result<BSTR> {
        Ok(BSTR::from(&*env::current_exe()?.to_string_lossy()))
    }
    fn Path(&self) -> Result<BSTR> {
        self.FullName()
    }
    fn Visible(&self) -> Result<VARIANT_BOOL> {
        Ok(false.into())
    }
    fn SetVisible(&self, _: VARIANT_BOOL) -> Result<()> {
        none()
    }
    fn StatusBar(&self) -> Result<VARIANT_BOOL> {
        Ok(false.into())
    }
    fn SetStatusBar(&self, _: VARIANT_BOOL) -> Result<()> {
        none()
    }
    fn StatusText(&self) -> Result<BSTR> {
        Ok(BSTR::new())
    }
    fn SetStatusText(&self, _: &BSTR) -> Result<()> {
        none()
    }
    fn ToolBar(&self) -> Result<i32> {
        Ok(0)
    }
    fn SetToolBar(&self, _: i32) -> Result<()> {
        none()
    }
    fn MenuBar(&self) -> Result<VARIANT_BOOL> {
        Ok(false.into())
    }
    fn SetMenuBar(&self, _: VARIANT_BOOL) -> Result<()> {
        none()
    }
    fn FullScreen(&self) -> Result<VARIANT_BOOL> {
        Ok(false.into())
    }
    fn SetFullScreen(&self, _: VARIANT_BOOL) -> Result<()> {
        none()
    }
}
