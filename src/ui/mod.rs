//! Cửa sổ chính.

mod actions;
mod clipboard;
mod controls;
mod dialogs;
mod icons;
mod list;
mod menus;
mod open;
mod places;
mod worker;

use std::{
    cell::{Cell, RefCell},
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    thread,
    time::Instant,
};

use windows::{
    Win32::{
        Foundation::{
            ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT,
            WPARAM,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::GetModuleHandleW,
            Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy},
            Threading::CreateMutexW,
        },
        UI::{
            Controls::NMHDR,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, DBT_DEVICEQUERYREMOVE, DBT_DEVTYP_HANDLE,
                DEV_BROADCAST_HANDLE, DEV_BROADCAST_HDR, DefWindowProcW, DestroyWindow,
                DispatchMessageW, FindWindowW, GetMessageW, GetWindowPlacement,
                GetWindowThreadProcessId, HDEVNOTIFY, IsIconic, MB_ICONERROR, MB_OK, MINMAXINFO,
                MSG, MessageBoxW, PostQuitMessage, REGISTER_NOTIFICATION_FLAGS,
                RegisterDeviceNotificationW, SW_HIDE, SW_RESTORE, SW_SHOWMAXIMIZED, SW_SHOWNORMAL,
                SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowPos,
                ShowWindow, TranslateMessage, UnregisterDeviceNotification, WINDOWPLACEMENT,
                WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_COPYDATA,
                WM_CTLCOLORSTATIC, WM_DESTROY, WM_DEVICECHANGE, WM_DPICHANGED, WM_ENDSESSION,
                WM_GETMINMAXINFO, WM_NOTIFY, WM_QUERYENDSESSION, WM_SIZE,
            },
        },
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

use crate::{
    list as folder_list,
    list::watch::Watch,
    model::{entry::Entry, format, history::Tab, settings::Settings},
    ops::{Report, Target, own},
    win::{explain, from_wide, known_folder, volume},
};
use controls::Ui;
use worker::{Mailbox, Worker};

const CLASS_NAME: PCWSTR = w!("QCfileWindow");
const TITLE: PCWSTR = w!("QCfile");
/// Có tin mới trong hộp thư của các luồng.
const WM_EVENT: u32 = WM_APP + 1;
/// Lựa chọn trong danh sách đổi; gom lại để tính dòng trạng thái một lần.
const WM_SELECTION: u32 = WM_APP + 2;
/// Bôi đen phần tên, chừa đuôi file, khi bắt đầu đổi tên.
const WM_SELECT_STEM: u32 = WM_APP + 3;

/// Ô đổi tên vừa đóng, có tên mới.
const WM_RENAME: u32 = WM_APP + 4;

/// Tin từ các luồng khác.
pub enum Event {
    Listed {
        run: u64,
        result: std::result::Result<Vec<Entry>, String>,
        /// Thư mục cha gần nhất còn mở được, khi thư mục này đã mất.
        fallback: Option<PathBuf>,
        /// Đọc xong lúc nào, tính từ lúc hỏi.
        millis: u128,
    },
    Changed(u64),
    Icon(PathBuf, i32),
    Drives(Vec<volume::Drive>),
    Progress(String),
    Done {
        report: Report,
        undo: Option<String>,
        redo: Option<String>,
        clipboard: u32,
    },
    Unfinished(Vec<own::Unfinished>),
}

pub struct App {
    ui: Ui,
    mail: Mailbox,
    inbox: Receiver<Event>,
    worker: Worker,
    settings: Settings,
    tabs: Vec<Tab>,
    active: usize,
    /// Số thứ tự lần đọc thư mục; kết quả của lần cũ bị bỏ.
    run: u64,
    watch: Option<(PathBuf, Watch, Option<HDEVNOTIFY>)>,
    /// Các tên cần chọn sẵn sau lần đọc tới.
    select_next: Vec<OsString>,
    /// Vừa tạo thư mục: mở sẵn ô đặt tên khi danh sách có nó.
    name_next: bool,
    /// Số việc đang làm hoặc đang chờ.
    busy: usize,
    closing: bool,
    undo: Option<String>,
    redo: Option<String>,
    message: String,
    places: Vec<places::Place>,
    drives: Vec<volume::Drive>,
    /// Đang đổi tên tại chỗ: hoãn đọc lại danh sách.
    editing: Option<Target>,
    /// Tên mới vừa gõ, chờ hỏi và làm.
    renaming: Option<(Target, String)>,
    stale: bool,
}

thread_local! {
    // Chỉ luồng giao diện dùng. Control gọi ngược lại trong lúc đang mượn thì `with` bỏ qua,
    // nên việc nào cần phản hồi của control phải để ngoài `with`.
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static LAST_FOCUS: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

fn with<T>(action: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(action))
}

/// Một cửa sổ duy nhất: đã mở rồi thì đưa cửa sổ cũ lên và mở thêm tab ở đó.
fn hand_over(path: Option<&Path>) -> bool {
    // Bài thử dùng dữ liệu riêng thì mở cửa sổ riêng.
    if env::var_os("QCFILE_DU_LIEU").is_some() {
        return false;
    }
    // SAFETY: mutex giữ tới khi app thoát; mọi con trỏ sống tới hết câu lệnh.
    unsafe {
        let made = CreateMutexW(None, false, w!("Local\\QCfile-mot-cua-so"));
        if made.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let Ok(window) = FindWindowW(CLASS_NAME, None) else {
            return false;
        };
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let _ = AllowSetForegroundWindow(process);
        let text = HSTRING::from(path.map_or(Path::new(""), |path| path).as_os_str());
        let data = COPYDATASTRUCT {
            dwData: 1,
            cbData: (text.len() * 2) as u32,
            lpData: text.as_ptr() as *mut _,
        };
        SendMessageW(
            window,
            WM_COPYDATA,
            None,
            Some(LPARAM(&raw const data as isize)),
        );
    }
    true
}

/// Mở cửa sổ chính và chạy tới khi người dùng đóng.
pub fn run() -> Result<()> {
    let asked = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|path| path.is_dir());
    if hand_over(asked.as_deref()) {
        return Ok(());
    }
    // SAFETY: bật COM kiểu STA cho luồng giao diện; giữ tới khi app thoát.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut settings = own::settings_file()
        .and_then(|file| fs::read_to_string(file).ok())
        .map_or_else(Settings::default, |text| Settings::parse(&text));
    if let Some(path) = asked {
        settings.active = settings.tabs.len();
        settings.tabs.push(path);
    }
    if settings.tabs.is_empty() {
        settings.tabs.push(home());
    }
    // SAFETY: con trỏ truyền vào là chuỗi tĩnh hoặc biến cục bộ còn sống khi gọi.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let window = controls::create_window(instance, window_proc)?;
        let ui = controls::create(window, instance)?;
        let (mail, inbox) = Mailbox::new(window);
        let worker = Worker::start(mail.clone(), sandbox(&settings)).ok_or_else(|| {
            Error::new(windows::Win32::Foundation::E_FAIL, "Không tạo được luồng")
        })?;
        list::start(icons::start(mail.clone()));
        let tabs: Vec<Tab> = settings.tabs.iter().cloned().map(Tab::new).collect();
        let active = settings.active.min(tabs.len() - 1);
        APP.set(Some(App {
            ui,
            mail,
            inbox,
            worker,
            tabs,
            active,
            run: 0,
            watch: None,
            select_next: Vec::new(),
            name_next: false,
            busy: 0,
            closing: false,
            undo: None,
            redo: None,
            message: String::new(),
            places: Vec::new(),
            drives: Vec::new(),
            editing: None,
            renaming: None,
            stale: false,
            settings,
        }));
        with(|app| app.first_show());
        message_loop(ui)
    }
}

fn home() -> PathBuf {
    use windows::Win32::UI::Shell::FOLDERID_Profile;
    known_folder(&FOLDERID_Profile).unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn sandbox(settings: &Settings) -> Option<PathBuf> {
    settings.sandbox_on.then(|| settings.sandbox.clone())
}

pub fn show_error(text: &str) {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | MB_ICONERROR);
    }
}

fn message_loop(ui: Ui) -> Result<()> {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` là biến cục bộ hợp lệ trong suốt vòng lặp.
        unsafe {
            match GetMessageW(&mut message, None, 0, 0).0 {
                -1 => return Err(Error::from_thread()),
                0 => return Ok(()),
                _ if menus::shortcut(ui, &message) => {}
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

impl App {
    fn first_show(&mut self) {
        let window = self.ui.window;
        // SAFETY: `window` là cửa sổ của luồng này.
        unsafe {
            let dpi = GetDpiForWindow(window) as i32;
            self.ui.set_dpi(dpi);
            let [x, y, width, height] = self.settings.window.unwrap_or([i32::MIN, 0, 1000, 640]);
            let (x, y, width, height) =
                controls::on_screen(x, y, width * dpi / 96, height * dpi / 96);
            let _ = SetWindowPos(
                window,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            self.ui.set_columns(self.settings.columns);
            self.ui.set_sort(self.settings.sort);
            self.show_tabs();
            self.show_banner();
            self.show_places();
            self.ui.layout();
            let how = if self.settings.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            };
            let _ = ShowWindow(window, how);
        }
        self.load();
        self.find_drives();
        self.ui.focus_list();
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn folder(&self) -> PathBuf {
        self.tab().path().to_owned()
    }

    /// Đọc thư mục của tab đang xem ở luồng khác. Danh sách cũ vẫn hiện tới khi có danh sách mới.
    fn load(&mut self) {
        self.run += 1;
        self.stale = false;
        let (run, folder, mail) = (self.run, self.folder(), self.mail.clone());
        self.ui.set_address(&folder);
        self.ui.set_filter(&self.tab().filter.clone());
        self.ui.set_navigation(
            self.tab().can_go_back(),
            self.tab().can_go_forward(),
            folder.parent().is_some(),
        );
        let _ = thread::Builder::new()
            .name("doc-thu-muc".into())
            .spawn(move || {
                let start = Instant::now();
                let result = folder_list::read(&folder).map_err(|error| explain(error.code()));
                let fallback = match &result {
                    Err(_) if !folder.is_dir() => folder
                        .ancestors()
                        .skip(1)
                        .find(|parent| folder_list::read(parent).is_ok())
                        .map(Path::to_owned),
                    _ => None,
                };
                let millis = start.elapsed().as_millis();
                mail.send(Event::Listed {
                    run,
                    result,
                    fallback,
                    millis,
                });
            });
    }

    fn listed(
        &mut self,
        result: std::result::Result<Vec<Entry>, String>,
        fallback: Option<PathBuf>,
        millis: u128,
    ) {
        let folder = self.folder();
        if let Some(parent) = fallback {
            self.message = format!("Thư mục {} không còn nữa.", folder.display());
            self.tabs[self.active].replace(parent);
            self.show_tabs();
            return self.load();
        }
        let entries = match result {
            Ok(entries) => entries,
            Err(reason) => {
                self.message = format!("Không mở được thư mục này: {reason}.");
                Vec::new()
            }
        };
        if millis > 2000 {
            self.message = format!("Ổ đĩa chậm: đọc thư mục này mất {} giây.", millis / 1000);
        }
        let names = std::mem::take(&mut self.select_next);
        list::show(self.ui, &folder, entries, &self.view(), &names);
        self.start_watch(&folder);
        self.show_status();
    }

    fn view(&self) -> list::View {
        list::View {
            filter: self.tab().filter.clone(),
            show_hidden: self.settings.show_hidden,
            sort: self.settings.sort,
        }
    }

    fn start_watch(&mut self, folder: &Path) {
        if self.watch.as_ref().is_some_and(|(path, ..)| path == folder) {
            return;
        }
        self.stop_watch();
        // Ổ tháo lắp và ổ mạng: không giữ handle, để rút ra được. Danh sách đọc lại khi bấm F5
        // hoặc khi quay lại cửa sổ.
        if volume::is_detachable(folder) {
            return;
        }
        let (mail, run) = (self.mail.clone(), self.run);
        let path = folder.to_owned();
        if let Some(watch) = Watch::start(folder, move || mail.send(Event::Changed(run))) {
            let filter = DEV_BROADCAST_HANDLE {
                dbch_size: size_of::<DEV_BROADCAST_HANDLE>() as u32,
                dbch_devicetype: DBT_DEVTYP_HANDLE.0,
                dbch_handle: watch.handle(),
                ..Default::default()
            };
            // SAFETY: `filter` sống tới hết lời gọi; hủy đăng ký trong `stop_watch`.
            // Nhờ vậy Windows báo trước khi tháo ổ cứng gắn ngoài, và app nhả thư mục ra.
            let notify = unsafe {
                RegisterDeviceNotificationW(
                    HANDLE(self.ui.window.0),
                    (&raw const filter).cast(),
                    REGISTER_NOTIFICATION_FLAGS(0),
                )
            };
            self.watch = Some((path, watch, notify.ok()));
        }
    }

    fn stop_watch(&mut self) {
        if let Some((_, watch, notify)) = self.watch.take() {
            if let Some(notify) = notify {
                // SAFETY: đăng ký do RegisterDeviceNotificationW trả về, hủy đúng một lần.
                let _ = unsafe { UnregisterDeviceNotification(notify) };
            }
            drop(watch);
        }
    }

    /// Đọc lại thư mục đang xem, giữ các mục đang chọn.
    fn refresh(&mut self) {
        if self.editing.is_some() {
            self.stale = true; // Đọc lại lúc này sẽ đóng ô đang gõ tên.
        } else {
            self.load();
        }
    }

    fn find_drives(&self) {
        let mail = self.mail.clone();
        let _ = thread::Builder::new()
            .name("doc-o-dia".into())
            .spawn(move || mail.send(Event::Drives(volume::drives())));
    }

    fn show_status(&self) {
        let (count, chosen, files, bytes) = list::totals(self.ui);
        let mut text = format!("{} mục", format::count(count as u64));
        if chosen > 0 {
            text += &format!(", đang chọn {}", format::count(chosen as u64));
            if files > 0 {
                text += &format!(" ({})", format::size(bytes));
            }
        }
        self.ui.set_status(&text, &self.message);
    }

    fn say(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.show_status();
    }

    fn remember(&mut self) {
        let mut place = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        // SAFETY: `place` là biến cục bộ, độ dài đã điền.
        unsafe {
            if GetWindowPlacement(self.ui.window, &mut place).is_ok() {
                let dpi = GetDpiForWindow(self.ui.window).max(1) as i32;
                let area = place.rcNormalPosition;
                self.settings.window = Some([
                    area.left,
                    area.top,
                    (area.right - area.left) * 96 / dpi,
                    (area.bottom - area.top) * 96 / dpi,
                ]);
                self.settings.maximized = place.showCmd == SW_SHOWMAXIMIZED.0 as u32;
            }
        }
        self.settings.columns = self.ui.columns();
        self.settings.tabs = self.tabs.iter().map(|tab| tab.path().to_owned()).collect();
        self.settings.active = self.active;
    }

    fn save(&mut self) {
        self.remember();
        if own::write_settings(&self.settings.text()).is_err() {
            self.message = "Không lưu được cài đặt.".into();
        }
    }
}

/// Xử lý tin của các luồng. Phần nào mở hộp thoại thì chạy sau khi đã thả `APP`.
fn drain() {
    while let Some(Some(event)) = with(|app| app.inbox.try_recv().ok()) {
        match event {
            Event::Listed {
                run,
                result,
                fallback,
                millis,
            } => {
                let name_it = with(|app| {
                    if run != app.run {
                        return None;
                    }
                    if app.editing.is_some() {
                        app.stale = true;
                        return None;
                    }
                    let made = app.name_next && app.busy == 0 && app.select_next.len() == 1;
                    app.listed(result, fallback, millis);
                    app.name_next &= !made;
                    made.then_some(app.ui)
                });
                if let Some(Some(ui)) = name_it {
                    list::edit_focused(ui);
                }
            }
            Event::Changed(run) => {
                with(|app| {
                    // Luồng theo dõi mang số của lần đọc đã mở nó; tab đã đổi thì bỏ qua.
                    let current = app
                        .watch
                        .as_ref()
                        .is_some_and(|(path, ..)| *path == app.folder());
                    if current && run <= app.run {
                        app.refresh();
                    }
                });
            }
            Event::Icon(path, icon) => {
                if let Some(ui) = with(|app| app.ui) {
                    list::set_icon(ui, &path, icon);
                }
            }
            Event::Drives(drives) => {
                with(|app| {
                    app.drives = drives;
                    app.show_places();
                });
            }
            Event::Progress(text) => {
                with(|app| app.say(text));
            }
            Event::Done {
                report,
                undo,
                redo,
                clipboard,
            } => {
                done(report, undo, redo, clipboard);
            }
            Event::Unfinished(items) => actions::tell_unfinished(&items),
        }
    }
}

fn done(report: Report, undo: Option<String>, redo: Option<String>, clipboard: u32) {
    let shown = with(|app| {
        app.busy = app.busy.saturating_sub(1);
        if app.busy == 0 {
            // SAFETY: cửa sổ của luồng này; chưa đặt lý do nào thì hàm chỉ báo lỗi.
            let _ = unsafe { ShutdownBlockReasonDestroy(app.ui.window) };
        }
        app.undo = undo;
        app.redo = redo;
        if clipboard != 0 && report.finished {
            clipboard::clear_if(app.ui.window, clipboard);
        }
        let folder = app.folder();
        app.select_next = report
            .created
            .iter()
            .filter(|path| path.parent() == Some(&folder))
            .filter_map(|path| Some(path.file_name()?.to_owned()))
            .collect();
        if report.created.is_empty() {
            app.name_next = false;
        }
        if !report.message.is_empty() {
            app.message = report.message.clone();
        }
        app.refresh();
        app.find_drives();
        app.show_status();
        (app.ui.window, app.closing && app.busy == 0)
    });
    let Some((window, closing)) = shown else {
        return;
    };
    if !report.problems.is_empty() {
        const LIMIT: usize = 12;
        let mut text = report.problems[..report.problems.len().min(LIMIT)].join("\n");
        if report.problems.len() > LIMIT {
            text += &format!("\n...và {} mục khác.", report.problems.len() - LIMIT);
        }
        // Cửa sổ đang ẩn (đã bấm đóng) thì hộp thoại đứng một mình.
        let owner = if closing { HWND::default() } else { window };
        dialogs::info(owner, &report.message, &text);
    }
    if closing {
        // SAFETY: `window` là cửa sổ của luồng này.
        let _ = unsafe { DestroyWindow(window) };
    }
}

extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: mỗi con trỏ trong `lparam` đúng kiểu theo tài liệu của từng thông điệp và chỉ dùng
    // trong lúc xử lý thông điệp đó.
    unsafe {
        match message {
            WM_EVENT => drain(),
            WM_SELECTION => {
                list::selection_seen();
                with(|app| app.show_status());
            }
            WM_SELECT_STEM => {
                if let Some(ui) = with(|app| app.ui) {
                    list::select_stem(ui, wparam.0);
                }
            }
            WM_RENAME => actions::finish_rename(),
            WM_COMMAND => menus::command_message(wparam, lparam),
            WM_NOTIFY => {
                let header = &*(lparam.0 as *const NMHDR);
                if let Some(result) = actions::notify(header, lparam) {
                    return LRESULT(result);
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_CONTEXTMENU => menus::context(HWND(wparam.0 as *mut _), lparam),
            WM_SIZE => {
                if !IsIconic(window).as_bool() {
                    with(|app| app.ui.layout());
                }
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(window) as i32;
                info.ptMinTrackSize.x = 640 * dpi / 96;
                info.ptMinTrackSize.y = 360 * dpi / 96;
            }
            WM_DPICHANGED => {
                let area = *(lparam.0 as *const RECT);
                with(|app| app.ui.change_dpi((wparam.0 & 0xFFFF) as i32));
                let _ = SetWindowPos(
                    window,
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                with(|app| app.ui.layout());
            }
            WM_CTLCOLORSTATIC => {
                if let Some(Some(brush)) =
                    with(|app| app.ui.banner_color(HWND(lparam.0 as *mut _), wparam))
                {
                    return LRESULT(brush);
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_ACTIVATE => {
                if wparam.0 & 0xFFFF == 0 {
                    LAST_FOCUS.set(GetFocus());
                } else {
                    // Nơi không theo dõi được thì đọc lại khi quay về cửa sổ.
                    with(|app| {
                        if app.watch.is_none() && app.run > 0 && app.busy == 0 {
                            app.refresh();
                        }
                    });
                    // Trả con trỏ gõ về chỗ cũ; chỗ cũ không còn (ô đổi tên) thì về danh sách.
                    let last = LAST_FOCUS.get();
                    if last.is_invalid() || SetFocus(Some(last)).is_err() {
                        with(|app| app.ui.focus_list());
                    }
                }
            }
            WM_DEVICECHANGE => {
                if wparam.0 as u32 == DBT_DEVICEQUERYREMOVE && lparam.0 != 0 {
                    let header = &*(lparam.0 as *const DEV_BROADCAST_HDR);
                    if header.dbch_devicetype == DBT_DEVTYP_HANDLE {
                        with(|app| app.stop_watch());
                    }
                }
                with(|app| app.find_drives());
                return LRESULT(1);
            }
            WM_COPYDATA => {
                let data = &*(lparam.0 as *const COPYDATASTRUCT);
                if data.dwData == 1 {
                    let text = if data.cbData == 0 || data.lpData.is_null() {
                        &[][..]
                    } else {
                        std::slice::from_raw_parts(
                            data.lpData.cast::<u16>(),
                            data.cbData as usize / 2,
                        )
                    };
                    let path = PathBuf::from(from_wide(text));
                    // Đang ẩn để làm nốt việc rồi thoát: hiện lại, không thoát nữa.
                    if with(|app| std::mem::take(&mut app.closing)) == Some(true) {
                        let _ = ShowWindow(window, SW_SHOWNORMAL);
                    } else if IsIconic(window).as_bool() {
                        let _ = ShowWindow(window, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(window);
                    if path.is_absolute() {
                        with(|app| app.new_tab(path));
                    }
                    return LRESULT(1);
                }
            }
            WM_QUERYENDSESSION => {
                // Đang chép dở: Windows hiện lý do và để người dùng chọn chờ hay vẫn tắt máy.
                let busy = with(|app| app.busy > 0) == Some(true);
                if busy {
                    let _ = ShutdownBlockReasonCreate(window, w!("QCfile đang chép hoặc xóa file"));
                }
                return LRESULT(isize::from(!busy));
            }
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    with(|app| app.save());
                }
            }
            WM_CLOSE => {
                let busy = with(|app| {
                    app.save();
                    app.closing = app.busy > 0;
                    app.closing
                });
                if busy == Some(true) {
                    // Đang chép dở: ẩn đi, làm xong mới thoát.
                    let _ = ShowWindow(window, SW_HIDE);
                } else {
                    let _ = DestroyWindow(window);
                }
            }
            WM_DESTROY => {
                with(|app| app.stop_watch());
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}
