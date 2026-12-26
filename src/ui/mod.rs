//! Cửa sổ chính.

mod actions;
mod app;
mod batch;
mod branches;
mod clipboard;
mod columns;
mod controls;
mod crumbs;
mod details;
mod dialogs;
mod drag;
mod drop;
mod headings;
mod icons;
mod list;
mod look;
mod menus;
mod notify;
mod open;
mod opener;
mod opening;
mod places;
mod preview;
mod previewer;
mod search;
mod shell_host;
mod shell_menu;
mod split;
mod tabs;
mod theme;
mod thumbs;
mod worker;

use std::{
    cell::{Cell, RefCell},
    env,
    ffi::{OsStr, OsString},
    fs, io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT,
            RECT, WPARAM,
        },
        System::{
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::GetModuleHandleW,
            Ole::OleInitialize,
            Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy},
            Threading::CreateMutexW,
        },
        UI::{
            Controls::NMHDR,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::{
                AllowSetForegroundWindow, DBT_DEVICEQUERYREMOVE, DBT_DEVTYP_HANDLE,
                DEV_BROADCAST_HDR, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
                GetMessageW, GetWindowThreadProcessId, HDEVNOTIFY, IsIconic, MB_ICONERROR, MB_OK,
                MINMAXINFO, MSG, MessageBoxW, PostQuitMessage, SW_HIDE, SW_RESTORE, SW_SHOWNORMAL,
                SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowPos,
                ShowWindow, TranslateMessage, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CLOSE,
                WM_COMMAND, WM_CONTEXTMENU, WM_COPYDATA, WM_CTLCOLORBTN, WM_CTLCOLOREDIT,
                WM_CTLCOLORSTATIC, WM_DESTROY, WM_DEVICECHANGE, WM_DPICHANGED, WM_ENDSESSION,
                WM_ERASEBKGND, WM_GETMINMAXINFO, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
                WM_NOTIFY, WM_QUERYENDSESSION, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SIZE,
            },
        },
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

use crate::{
    list::{search::Part, watch::Watch},
    model::{entry::Entry, history::Tab, place, settings::Settings},
    ops::{Report, Target, own},
    win::{known_folder, volume},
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
/// Ô gõ đường dẫn vừa mất con trỏ gõ.
const WM_ADDRESS_LEFT: u32 = WM_APP + 5;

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
    /// Kết quả tìm trong thư mục con.
    Found {
        run: u64,
        part: Part,
    },
    Icon(PathBuf, i32),
    /// Hình cho dạng lưới.
    Picture {
        key: thumbs::Key,
        pixels: i32,
        picture: Option<thumbs::Picture>,
    },
    /// Thư mục con của một dòng trong cột trái.
    Branches {
        item: isize,
        path: PathBuf,
        found: branches::Found,
    },
    Details(details::Batch),
    /// Nội dung cho khung xem trước.
    Preview {
        run: u64,
        loaded: previewer::Loaded,
    },
    Drives(Vec<volume::Drive>),
    /// Lối tắt vừa mở dẫn tới thư mục này.
    Folder(PathBuf),
    Progress(String),
    Done {
        report: Report,
        undo: Option<String>,
        redo: Option<String>,
        clipboard: u32,
    },
    Unfinished(Vec<own::Unfinished>),
    /// Menu chuột phải đã đóng.
    Menu {
        run: u64,
        answer: shell_menu::Answer,
    },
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
    /// Số việc đã giao và đã xong từ lúc mở app. Việc nào giao trước xong trước.
    submitted: u64,
    finished: u64,
    closing: bool,
    undo: Option<String>,
    redo: Option<String>,
    message: String,
    places: Vec<places::Place>,
    /// Số mục luôn có trong `places`; sau đó là các thư mục con đã bung ra.
    fixed_places: usize,
    branches: branches::Branches,
    reading: details::Reading,
    drives: Vec<volume::Drive>,
    /// Đang đổi tên tại chỗ: hoãn đọc lại danh sách.
    editing: Option<Target>,
    /// Tên mới vừa gõ, chờ hỏi và làm.
    renaming: Option<(Target, String)>,
    stale: bool,
    search: search::Search,
    menu: shell_menu::Asked,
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

/// Nhờ cửa sổ đang chạy mở một thư mục (`kind` là 1, có thể không kèm gì) hoặc chọn sẵn vài mục trong
/// cùng một thư mục (`kind` là 2). `false` là chưa có cửa sổ nào nhận.
fn send_to_window<'a>(kind: usize, paths: impl Iterator<Item = &'a Path>) -> bool {
    // Bài thử dùng dữ liệu riêng thì mở cửa sổ riêng.
    if env::var_os("QCFILE_DU_LIEU").is_some() {
        return false;
    }
    // Đường dẫn không bao giờ chứa ký tự 0.
    let wide: Vec<Vec<u16>> = paths
        .map(|path| path.as_os_str().encode_wide().collect())
        .collect();
    let text = wide.join(&0);
    // SAFETY: mọi con trỏ sống tới hết câu lệnh.
    unsafe {
        let Ok(window) = FindWindowW(CLASS_NAME, None) else {
            return false;
        };
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let _ = AllowSetForegroundWindow(process);
        let data = COPYDATASTRUCT {
            dwData: kind,
            cbData: (text.len() * 2) as u32,
            lpData: text.as_ptr() as *mut _,
        };
        // Cửa sổ vừa đóng mất trong lúc gửi thì trả về 0.
        SendMessageW(
            window,
            WM_COPYDATA,
            None,
            Some(LPARAM(&raw const data as isize)),
        )
        .0 != 0
    }
}

/// Một cửa sổ duy nhất: đã mở rồi thì đưa cửa sổ cũ lên và mở thêm tab ở đó.
fn hand_over(path: Option<&Path>) -> bool {
    if env::var_os("QCFILE_DU_LIEU").is_some() {
        return false;
    }
    // Có tiến trình khác mà chưa thấy cửa sổ: nó đang mở lên, hoặc đang thoát. Chờ biết là trường
    // hợp nào, để không có hai cửa sổ và không mất lần bấm này.
    for _ in 0..60 {
        // SAFETY: mutex của lần giữ được thì giữ tới khi app thoát; lần khác đóng lại ngay.
        unsafe {
            let made = CreateMutexW(None, false, w!("Local\\QCfile-mot-cua-so"));
            let is_first = GetLastError() != ERROR_ALREADY_EXISTS;
            let Ok(mutex) = made else {
                return false;
            };
            if is_first {
                return false;
            }
            if send_to_window(1, path.into_iter()) {
                return true;
            }
            let _ = CloseHandle(mutex);
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Thư mục hoặc nơi như This PC ghi trên dòng lệnh.
fn asked_path(text: &OsStr) -> Option<PathBuf> {
    // `"C:\"` trên dòng lệnh thành `C:"`: dấu \ cuối bị hiểu là để giữ dấu ngoặc kép.
    let path = match text.to_str().and_then(|text| text.strip_suffix('"')) {
        Some(text) => PathBuf::from(format!("{text}\\")),
        None => PathBuf::from(text),
    };
    match place::named(&path.to_string_lossy()) {
        Some(place) => Some(place),
        None => path.is_dir().then_some(path),
    }
}

/// Mở cửa sổ chính và chạy tới khi người dùng đóng.
pub fn run() -> Result<()> {
    if env::args_os()
        .nth(1)
        .is_some_and(|text| text == shell_menu::SWITCH)
    {
        // Lỗi thì cửa sổ chính tự dùng menu gọn, không cần báo.
        let _ = shell_host::run();
        shell_host::leave();
    }
    if env::args_os()
        .nth(1)
        .is_some_and(|text| text == opener::SWITCH)
    {
        return opener::run();
    }
    let asked = env::args_os().nth(1).and_then(|text| asked_path(&text));
    if hand_over(asked.as_deref()) {
        return Ok(());
    }
    // SAFETY: bật COM kiểu STA và kéo thả cho luồng giao diện; giữ tới khi app thoát.
    let _ = unsafe { OleInitialize(None) };
    let mut settings = match own::settings_file().map(fs::read_to_string) {
        Some(Ok(text)) => Settings::parse(&text),
        // Có file mà không đọc được: như file hỏng, bật chế độ thử.
        Some(Err(error)) if error.kind() != io::ErrorKind::NotFound => Settings::parse(""),
        _ => Settings::default(),
    };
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
        thumbs::start(&mail);
        preview::start(&mail);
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
            submitted: 0,
            finished: 0,
            closing: false,
            undo: None,
            redo: None,
            message: String::new(),
            places: Vec::new(),
            fixed_places: 0,
            branches: branches::Branches::default(),
            reading: details::Reading::default(),
            drives: Vec::new(),
            editing: None,
            renaming: None,
            stale: false,
            search: search::Search::default(),
            menu: shell_menu::Asked::default(),
            settings,
        }));
        with(|app| app.first_show());
        drop::start(ui);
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
    while next_message(ui)? {}
    Ok(())
}

/// Chờ và xử lý một tin. `false` là app phải thoát.
fn next_message(ui: Ui) -> Result<bool> {
    let mut message = MSG::default();
    // SAFETY: `message` là biến cục bộ hợp lệ trong suốt lời gọi.
    unsafe {
        match GetMessageW(&mut message, None, 0, 0).0 {
            -1 => return Err(Error::from_thread()),
            0 => return Ok(false),
            _ if menus::shortcut(ui, &message) => {}
            _ => {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    Ok(true)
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
            Event::Found { run, part } => {
                with(|app| app.found(run, part));
            }
            Event::Icon(path, icon) => {
                if let Some(ui) = with(|app| app.ui) {
                    list::set_icon(ui, &path, icon);
                }
            }
            Event::Picture {
                key,
                pixels,
                picture,
            } => {
                if let Some(ui) = with(|app| app.ui) {
                    thumbs::arrived(ui, key, pixels, picture.as_ref());
                }
            }
            Event::Branches { item, path, found } => {
                with(|app| app.branched(item, &path, found));
            }
            Event::Details(batch) => {
                with(|app| app.detailed(batch));
            }
            Event::Preview { run, loaded } => preview::loaded(run, loaded),
            Event::Drives(drives) => {
                with(|app| {
                    let changed = drives != app.drives;
                    app.drives = drives;
                    app.show_places();
                    if changed && place::is_computer(&app.folder()) {
                        app.refresh();
                    }
                });
            }
            Event::Folder(path) => {
                with(|app| app.go(path));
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
            Event::Menu { run, answer } => shell_menu::answered(run, &answer),
            Event::Unfinished(items) => actions::tell_unfinished(&items),
        }
    }
}

fn done(report: Report, undo: Option<String>, redo: Option<String>, clipboard: u32) {
    let shown = with(|app| {
        app.busy = app.busy.saturating_sub(1);
        app.finished += 1;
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
        let is_deep = app.view().is_deep();
        app.select_next = report
            .created
            .iter()
            .filter(|path| is_deep || path.parent() == Some(&folder))
            .filter_map(|path| Some(path.strip_prefix(&folder).ok()?.as_os_str().to_owned()))
            .collect();
        if report.created.is_empty() {
            app.name_next = false;
        }
        if !report.message.is_empty() {
            app.message = report.message.clone();
        }
        app.search.again = true;
        app.refresh();
        app.find_drives();
        app.show_status();
        (app.ui.window, app.closing && app.busy == 0)
    });
    let Some((window, closing)) = shown else {
        return;
    };
    drop::job_done();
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
                preview::follow();
            }
            WM_SELECT_STEM => {
                if let Some(ui) = with(|app| app.ui) {
                    list::select_stem(ui, wparam.0);
                }
            }
            WM_RENAME => notify::finish_rename(),
            WM_ADDRESS_LEFT => {
                // Chuyển sang app khác thì giữ ô đang gõ dở.
                let focus = GetFocus();
                with(|app| {
                    if !focus.is_invalid() && focus != app.ui.address {
                        app.ui.set_address(&app.folder());
                        app.ui.show_address_box(false);
                    }
                });
            }
            WM_COMMAND => menus::command_message(window, wparam),
            WM_NOTIFY => {
                let header = &*(lparam.0 as *const NMHDR);
                if let Some(result) = notify::notify(header, lparam) {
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
                with(|app| app.change_dpi((wparam.0 & 0xFFFF) as i32));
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
            WM_SETCURSOR | WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if split::mouse(message, wparam, lparam) {
                    return LRESULT(1);
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
            WM_ERASEBKGND if theme::is_dark() => {
                theme::erase(window, wparam);
                return LRESULT(1);
            }
            WM_CTLCOLOREDIT if theme::is_dark() => return LRESULT(theme::input_color(wparam)),
            WM_CTLCOLORBTN if theme::is_dark() => return LRESULT(theme::window_color(wparam)),
            WM_SETTINGCHANGE => {
                if let Some(ui) = with(|app| app.ui) {
                    theme::refresh(ui);
                }
                return DefWindowProcW(window, message, wparam, lparam);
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
                    if let Some(ui) = with(|app| app.ui) {
                        theme::refresh(ui);
                    }
                    // Nơi không theo dõi được thì đọc lại khi quay về cửa sổ.
                    with(|app| {
                        if app.watch.is_none() && app.run > 0 && app.busy == 0 {
                            app.refresh();
                        }
                    });
                    // Trả con trỏ gõ về chỗ cũ; chỗ cũ không còn (ô đổi tên) thì về danh sách.
                    // Đang đổi tên tại chỗ thì để yên: lấy mất con trỏ gõ là ô đổi tên đóng lại.
                    let last = LAST_FOCUS.get();
                    let editing = with(|app| app.editing.is_some()) != Some(false);
                    if !editing && (last.is_invalid() || SetFocus(Some(last)).is_err()) {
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
                if matches!(data.dwData, 1 | 2) {
                    // Đang mở lên hoặc đang bận: trả 0 để bên gửi thử lại, không làm mất yêu cầu.
                    if with(|_| ()).is_none() {
                        return LRESULT(0);
                    }
                    let text = if data.cbData == 0 || data.lpData.is_null() {
                        &[][..]
                    } else {
                        std::slice::from_raw_parts(
                            data.lpData.cast::<u16>(),
                            data.cbData as usize / 2,
                        )
                    };
                    let paths: Vec<PathBuf> = text
                        .split(|letter| *letter == 0)
                        .map(|path| PathBuf::from(OsString::from_wide(path)))
                        .collect();
                    // Đang ẩn để làm nốt việc rồi thoát: hiện lại, không thoát nữa.
                    if with(|app| std::mem::take(&mut app.closing)) == Some(true) {
                        let _ = ShowWindow(window, SW_SHOWNORMAL);
                    } else if IsIconic(window).as_bool() {
                        let _ = ShowWindow(window, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(window);
                    if data.dwData == 2 {
                        with(|app| app.show_items(&paths));
                    } else if let Some(path) = paths
                        .into_iter()
                        .find(|path| path.is_absolute() || place::is_virtual(path))
                    {
                        with(|app| app.show_folder(path));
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
                drop::stop(window);
                preview::stop();
                with(|app| app.stop_watch());
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
    }
    LRESULT(0)
}
