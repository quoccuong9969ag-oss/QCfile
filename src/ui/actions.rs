//! Các lệnh của người dùng. Hộp thoại và menu luôn mở khi không mượn `APP`.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command as Process,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Controls::{
            LVIF_STATE, LVM_CANCELEDITLABEL, LVM_GETEDITCONTROL, LVN_BEGINLABELEDITW,
            LVN_COLUMNCLICK, LVN_ENDLABELEDITW, LVN_GETDISPINFOW, LVN_ITEMCHANGED, LVN_ODFINDITEMW,
            LVN_ODSTATECHANGED, NM_CLICK, NM_DBLCLK, NM_RCLICK, NM_RETURN, NMHDR, NMLISTVIEW,
            NMLVDISPINFOW, NMLVFINDITEMW, TCHITTESTINFO, TCM_GETCURSEL, TCM_HITTEST, TCN_SELCHANGE,
        },
        Input::KeyboardAndMouse::GetFocus,
        WindowsAndMessaging::{GetCursorPos, PostMessageW},
    },
};

use super::{
    App, WM_RENAME, WM_SELECT_STEM, clipboard,
    controls::{ID_LIST, ID_PLACES, ID_TABS, Ui, send, text_of},
    dialogs, home, list,
    menus::{self, Command},
    open::{How, open},
    places, sandbox, with,
};
use crate::{
    model::{entry::Column, history::Tab, names},
    ops::{Job, Target, own},
    win::explain_io,
};

impl App {
    pub fn go(&mut self, path: PathBuf) {
        if path == self.folder() {
            return self.refresh();
        }
        self.tabs[self.active].go(path);
        self.arrived();
    }

    /// Đã đổi thư mục hoặc đổi tab.
    fn arrived(&mut self) {
        self.name_next = false;
        self.message.clear();
        self.show_tabs();
        self.mark_place();
        self.load();
    }

    fn up(&mut self) {
        let folder = self.folder();
        if let Some(parent) = folder
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            // Đứng sẵn ở thư mục vừa ra, để đi vào lại được ngay.
            self.select_next = folder
                .file_name()
                .map(ToOwned::to_owned)
                .into_iter()
                .collect();
            self.go(parent.to_owned());
        }
    }

    fn step(&mut self, back: bool) {
        let old = self.folder();
        let tab = &mut self.tabs[self.active];
        if if back {
            tab.go_back()
        } else {
            tab.go_forward()
        } {
            if old.parent() == Some(tab.path()) {
                self.select_next = old.file_name().map(ToOwned::to_owned).into_iter().collect();
            }
            self.arrived();
        }
    }

    pub fn new_tab(&mut self, path: PathBuf) {
        self.active += 1;
        self.tabs.insert(self.active, Tab::new(path));
        self.arrived();
    }

    fn switch_tab(&mut self, index: usize) {
        if index < self.tabs.len() && index != self.active {
            self.active = index;
            self.arrived();
        }
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            return self.say("Đây là tab cuối cùng. Bấm X ở góc cửa sổ để thoát.");
        }
        let is_current = index == self.active;
        self.tabs.remove(index);
        if index < self.active || self.active == self.tabs.len() {
            self.active -= 1;
        }
        if is_current {
            self.arrived();
        } else {
            self.show_tabs();
        }
    }

    pub fn show_tabs(&self) {
        let names: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| {
                let path = tab.path();
                let name = path
                    .file_name()
                    .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy());
                if name.chars().count() > 24 {
                    // Dấu & trong tên thư mục phải viết đôi mới hiện ra.
                    name.chars()
                        .take(23)
                        .chain(['…'])
                        .collect::<String>()
                        .replace('&', "&&")
                } else {
                    name.replace('&', "&&")
                }
            })
            .collect();
        self.ui.set_tabs(&names, self.active);
    }

    pub fn show_banner(&mut self) {
        let folder = self.settings.sandbox.display();
        let text = self.settings.sandbox_on.then(|| {
            if self.settings.sandbox.as_os_str().is_empty() {
                "Chế độ thử: chưa chọn thư mục thử nên chỉ xem được. Bấm vào đây để chọn.".into()
            } else {
                format!("Chế độ thử: chỉ sửa được trong {folder}. Bấm vào đây để chọn chỗ khác.")
            }
        });
        self.ui.set_banner(text.as_deref());
    }

    pub fn pin(&mut self, path: &Path, on: bool) {
        self.settings.pins.retain(|pin| pin != path);
        if on {
            self.settings.pins.push(path.to_owned());
        }
        self.show_places();
        self.save();
    }

    /// Giao việc cho luồng thao tác.
    fn submit(&mut self, job: Job, clipboard: u32) {
        self.busy += 1;
        self.say(if self.busy > 1 {
            "Đã xếp hàng, chờ việc trước xong."
        } else {
            "Đang làm..."
        });
        self.worker.run(job, clipboard);
    }

    fn sort_by(&mut self, column: usize) {
        let Some(column) = Column::ALL.get(column).copied() else {
            return;
        };
        let sort = &mut self.settings.sort;
        if sort.column == column {
            sort.descending = !sort.descending;
        } else {
            sort.column = column;
            // Ngày và cỡ: bấm lần đầu thì mới nhất, lớn nhất lên trên.
            sort.descending = matches!(column, Column::Modified | Column::Size);
        }
        self.ui.set_sort(self.settings.sort);
        list::rearrange(self.ui, &self.view());
    }
}

fn ui() -> Option<Ui> {
    with(|app| app.ui)
}

pub fn run(command: Command) {
    let Some(ui) = ui() else {
        return;
    };
    cancel_edit(ui);
    match command {
        Command::Back => _ = with(|app| app.step(true)),
        Command::Forward => _ = with(|app| app.step(false)),
        Command::Up => _ = with(App::up),
        Command::Menu => menus::main_menu(),
        Command::Open => open_selected(ui),
        Command::OpenWith => open_one(ui, How::With),
        Command::Properties => open_one(ui, How::Properties),
        Command::OpenInTab => {
            if let [(target, entry)] = &list::selected(ui)[..]
                && entry.is_dir()
            {
                with(|app| app.new_tab(target.path.clone()));
            }
        }
        Command::Refresh => {
            with(|app| {
                app.message.clear();
                app.refresh();
                app.find_drives();
            });
        }
        Command::GoToAddress => go_to_address(ui),
        Command::FocusAddress => focus_input(ui, ui.address),
        Command::FocusFilter => focus_input(ui, ui.filter),
        Command::LeaveFilter => {
            list::select_first(ui);
            ui.focus_list();
        }
        Command::NewTab => {
            with(|app| app.new_tab(app.folder()));
        }
        Command::CloseTab => _ = with(|app| app.close_tab(app.active)),
        Command::NextTab => _ = with(|app| app.switch_tab((app.active + 1) % app.tabs.len())),
        Command::PreviousTab => {
            with(|app| app.switch_tab((app.active + app.tabs.len() - 1) % app.tabs.len()));
        }
        Command::NextControl => next_control(ui),
        Command::Cut | Command::Copy => copy(ui, command == Command::Cut),
        Command::Paste => paste(ui),
        Command::Rename => {
            if can_edit(ui) {
                list::edit_focused(ui);
            }
        }
        Command::Recycle | Command::DeleteForever => {
            let targets = targets(ui);
            if !targets.is_empty() && can_edit(ui) {
                let job = if command == Command::Recycle {
                    Job::Recycle
                } else {
                    Job::DeleteForever
                };
                with(|app| app.submit(job(targets), 0));
            }
        }
        Command::Undo | Command::Redo => {
            let job = if command == Command::Undo {
                Job::Undo
            } else {
                Job::Redo
            };
            with(|app| {
                let has = if command == Command::Undo {
                    &app.undo
                } else {
                    &app.redo
                };
                if has.is_some() || app.busy > 0 {
                    app.submit(job, 0);
                } else {
                    app.say("Không có việc nào để hoàn tác hay làm lại.");
                }
            });
        }
        Command::NewFolder => {
            if can_edit(ui) {
                with(|app| {
                    app.submit(Job::NewFolder(app.folder()), 0);
                    app.name_next = true;
                });
            }
        }
        Command::Zip => {
            let paths: Vec<PathBuf> = targets(ui).into_iter().map(|target| target.path).collect();
            if !paths.is_empty() && can_edit(ui) {
                with(|app| app.submit(Job::Zip(paths, app.folder()), 0));
            }
        }
        Command::Unzip => {
            if let [target] = &targets(ui)[..]
                && can_edit(ui)
            {
                with(|app| app.submit(Job::Unzip(target.path.clone(), app.folder()), 0));
            }
        }
        Command::CopyPath => copy_path(ui),
        Command::Pin => {
            let path = match &list::selected(ui)[..] {
                [(target, entry)] if entry.is_dir() => Some(target.path.clone()),
                _ => with(|app| app.folder()),
            };
            if let Some(path) = path {
                with(|app| app.pin(&path, true));
            }
        }
        Command::SelectAll => list::select_all(ui),
        Command::Stop => stop(ui),
        Command::ShowHidden => {
            with(|app| {
                app.settings.show_hidden = !app.settings.show_hidden;
                list::rearrange(app.ui, &app.view());
            });
        }
        Command::Sandbox => toggle_sandbox(ui),
        Command::PickSandbox => _ = pick_sandbox(ui),
        Command::ShowJournal => show_journal(ui),
        Command::ClearJournal => {
            let text = "Nhật ký ghi tên và chỗ của những file đã xóa, chép, chuyển, đổi tên. Xóa nhật \
                        ký không ảnh hưởng tới file nào.";
            if with(|app| app.busy == 0) != Some(true) {
                with(|app| app.say("Đang có việc chạy, hãy chờ xong rồi xóa nhật ký."));
            } else if dialogs::confirm(
                ui.window,
                "Xóa toàn bộ nhật ký?",
                text,
                "Xóa nhật ký",
                "Không",
            ) {
                own::clean_journal(true);
                with(|app| app.say("Đã xóa nhật ký."));
            }
        }
        Command::About => dialogs::info(
            ui.window,
            concat!("QCfile ", env!("CARGO_PKG_VERSION")),
            "Quản lý file nhẹ, chạy cạnh File Explorer. App không kết nối mạng và không gửi gì đi \
             đâu.\n\nCài đặt và nhật ký nằm trong %LOCALAPPDATA%\\QCfile.",
        ),
    }
}

/// Các mục sẽ bị lệnh sửa đụng tới. Danh sách trên màn hình chưa phải của thư mục đang mở thì
/// không trả về gì.
fn targets(ui: Ui) -> Vec<Target> {
    if with(|app| app.folder()) != Some(list::folder()) {
        with(|app| app.say("Thư mục đang được đọc, hãy thử lại sau giây lát."));
        return Vec::new();
    }
    list::selected(ui)
        .into_iter()
        .map(|(target, _)| target)
        .collect()
}

/// Chế độ thử đang bật mà chưa có thư mục thử thì mời chọn.
fn can_edit(ui: Ui) -> bool {
    let missing =
        with(|app| app.settings.sandbox_on && app.settings.sandbox.as_os_str().is_empty());
    match missing {
        Some(true) => {
            let dialog = dialogs::Dialog {
                title: "Chế độ thử đang bật",
                text: "QCfile chỉ sửa file trong một thư mục thử do bạn chọn. Hãy chép vài file không \
                       quan trọng vào một thư mục riêng, rồi chọn thư mục đó.",
                buttons: &["Chọn thư mục thử", "Để sau"],
                ..Default::default()
            };
            if dialog.show(ui.window).0 == Some(0) {
                pick_sandbox(ui);
            }
            // Chọn xong thì bấm lại lệnh: người dùng cần thấy thư mục mình vừa chọn đã.
            false
        }
        Some(false) => true,
        None => false,
    }
}

fn pick_sandbox(ui: Ui) -> bool {
    let Some(path) = dialogs::pick_folder(ui.window, "Chọn thư mục thử") else {
        return false;
    };
    with(|app| {
        app.settings.sandbox = path.clone();
        app.settings.sandbox_on = true;
        app.worker.set_sandbox(sandbox(&app.settings));
        app.show_banner();
        app.save();
        app.go(path);
    });
    true
}

fn toggle_sandbox(ui: Ui) {
    let Some(on) = with(|app| app.settings.sandbox_on) else {
        return;
    };
    let text = "QCfile sẽ xóa, chuyển, đổi tên được file ở mọi nơi, trừ các thư mục của Windows. Chỉ \
                tắt khi bạn đã dùng thử và thấy ổn.";
    if on
        && !dialogs::confirm(
            ui.window,
            "Tắt chế độ thử?",
            text,
            "Tắt chế độ thử",
            "Giữ bật",
        )
    {
        return;
    }
    with(|app| {
        app.settings.sandbox_on = !on;
        app.worker.set_sandbox(sandbox(&app.settings));
        app.show_banner();
        app.save();
    });
}

fn open_selected(ui: Ui) {
    const MANY: usize = 10;
    let chosen = list::selected(ui);
    if let [(target, entry)] = &chosen[..]
        && entry.is_dir()
    {
        with(|app| app.go(target.path.clone()));
        return;
    }
    let files: Vec<PathBuf> = chosen
        .into_iter()
        .filter(|(_, entry)| !entry.is_dir())
        .map(|(target, _)| target.path)
        .collect();
    let title = format!("Mở cùng lúc {} file?", files.len());
    if files.len() > MANY && !dialogs::confirm(ui.window, &title, "", "Mở hết", "Không") {
        return;
    }
    for path in files {
        open_path(ui, path, How::Default);
    }
}

fn open_path(ui: Ui, path: PathBuf, how: How) {
    if path.to_str().is_none_or(names::is_misread) {
        let text = "Windows đọc sai tên này (kết thúc bằng dấu chấm, dấu cách, hoặc tên như nul, \
                    con) nên có thể mở nhầm file khác. QCfile không mở để tránh nhầm.";
        dialogs::info(ui.window, "Không mở được mục này", text);
        return;
    }
    if let Some(mail) = with(|app| app.mail.clone()) {
        open(mail, path, how);
    }
}

fn open_one(ui: Ui, how: How) {
    match &list::selected(ui)[..] {
        [(target, _)] => open_path(ui, target.path.clone(), how),
        [] if how == How::Properties => {
            if let Some(folder) = with(|app| app.folder()) {
                open_path(ui, folder, how);
            }
        }
        _ => {}
    }
}

/// Đường dẫn gõ vào ô địa chỉ: nhận dấu ngoặc kép, `%BIẾN%`, và đường dẫn tới file.
fn go_to_address(ui: Ui) {
    let typed = text_of(ui.address);
    let typed = expand(typed.trim().trim_matches('"'));
    let mut path = PathBuf::from(&typed);
    if typed.is_empty() {
        path = home();
    } else if typed.len() == 2 && typed.ends_with(':') {
        path = PathBuf::from(format!("{typed}\\"));
    }
    // Bỏ dấu \ cuối để so được với đường dẫn đang mở.
    let path: PathBuf = path.components().collect();
    let has_dots = path
        .components()
        .any(|part| part == std::path::Component::ParentDir);
    if !path.is_absolute() || has_dots {
        with(|app| app.say("Hãy gõ đủ đường dẫn, ví dụ D:\\Tài liệu."));
        return;
    }
    with(|app| {
        if path.is_file()
            && let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        {
            app.select_next = vec![name.to_owned()];
            app.go(parent.to_owned());
        } else {
            app.go(path);
        }
        app.ui.focus_list();
    });
}

fn expand(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or_default().to_owned();
    while let Some(name) = parts.next() {
        match (env::var(name), parts.next()) {
            (Ok(value), Some(rest)) => out += &format!("{value}{rest}"),
            (_, Some(rest)) => out += &format!("%{name}%{rest}"),
            (_, None) => out += &format!("%{name}"),
        }
    }
    out
}

fn focus_input(ui: Ui, input: HWND) {
    use windows::Win32::UI::Controls::EM_SETSEL;
    ui.focus(input);
    send(input, EM_SETSEL, 0, -1);
}

fn next_control(ui: Ui) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
    let order = [ui.list, ui.address, ui.filter, ui.places];
    // SAFETY: hai hàm không có điều kiện gì.
    let (focus, back) = unsafe { (GetFocus(), GetKeyState(VK_SHIFT.0.into()) < 0) };
    let at = order
        .iter()
        .position(|control| *control == focus)
        .unwrap_or(0);
    let step = if back { order.len() - 1 } else { 1 };
    focus_input_or_control(ui, order[(at + step) % order.len()]);
}

fn focus_input_or_control(ui: Ui, control: HWND) {
    if control == ui.address || control == ui.filter {
        focus_input(ui, control);
    } else {
        ui.focus(control);
    }
}

/// Esc: dừng việc đang chạy, hoặc bỏ lọc, hoặc quay về danh sách.
fn stop(ui: Ui) {
    with(|app| {
        if app.busy > 0 {
            app.worker.stop();
            app.say("Đang dừng...");
        } else if !app.tab().filter.is_empty() {
            app.tabs[app.active].filter.clear();
            app.ui.set_filter("");
            list::rearrange(app.ui, &app.view());
        } else {
            app.ui.set_address(&app.folder());
        }
    });
    ui.focus_list();
}

pub fn filter_changed() {
    with(|app| {
        let text = text_of(app.ui.filter);
        if text != app.tab().filter {
            app.tabs[app.active].filter = text;
            list::rearrange(app.ui, &app.view());
        }
    });
}

fn copy(ui: Ui, is_cut: bool) {
    let paths: Vec<PathBuf> = targets(ui).into_iter().map(|target| target.path).collect();
    if paths.is_empty() {
        return;
    }
    if paths
        .iter()
        .any(|path| path.to_str().is_none_or(names::is_misread))
    {
        with(|app| {
            app.say("Có tên mà Windows đọc sai, không đưa lên clipboard để tránh nhầm file.")
        });
        return;
    }
    let text = if clipboard::put_files(ui.window, &paths, is_cut) {
        let verb = if is_cut { "cắt" } else { "chép" };
        format!("Đã {verb} {} mục, bấm Ctrl+V ở nơi cần đặt.", paths.len())
    } else {
        "App khác đang giữ clipboard, hãy thử lại.".into()
    };
    with(|app| app.say(text));
}

fn paste(ui: Ui) {
    let Some(files) = clipboard::files(ui.window).filter(|files| !files.paths.is_empty()) else {
        with(|app| app.say("Clipboard không có file nào."));
        return;
    };
    if !can_edit(ui) {
        return;
    }
    with(|app| {
        let to = app.folder();
        if files.is_cut {
            app.submit(Job::Move(files.paths, to), files.sequence);
        } else {
            app.submit(Job::Copy(files.paths, to), 0);
        }
    });
}

fn copy_path(ui: Ui) {
    let mut paths: Vec<PathBuf> = list::selected(ui)
        .into_iter()
        .map(|(target, _)| target.path)
        .collect();
    if paths.is_empty() {
        paths.extend(with(|app| app.folder()));
    }
    let lines: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let done = clipboard::put_text(ui.window, &lines.join("\r\n"));
    with(|app| {
        app.say(if done {
            "Đã chép đường dẫn."
        } else {
            "App khác đang giữ clipboard."
        })
    });
}

fn show_journal(ui: Ui) {
    let Some(file) = own::journal_file().filter(|file| file.exists()) else {
        dialogs::info(
            ui.window,
            "Tháng này chưa có nhật ký",
            "QCfile chưa sửa file nào.",
        );
        return;
    };
    let folder =
        env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    if let Err(error) = Process::new(folder.join(r"System32\notepad.exe"))
        .arg(file)
        .spawn()
    {
        dialogs::info(ui.window, "Không mở được Notepad", &explain_io(&error));
    }
}

/// Báo việc lần trước bị tắt ngang.
pub fn tell_unfinished(items: &[own::Unfinished]) {
    let Some(ui) = ui() else {
        return;
    };
    let mut text = String::from(
        "Lần trước QCfile hoặc máy bị tắt khi đang làm dở. Hãy xem các mục này còn đủ không:\n\n",
    );
    let pairs: Vec<_> = items
        .iter()
        .flat_map(|item| item.items.iter().map(move |pair| (&item.work, pair)))
        .collect();
    for (work, (from, to)) in pairs.iter().take(6) {
        text += &format!("•  {work}: {}", from.display());
        if !to.as_os_str().is_empty() {
            text += &format!("\n    tới {}", to.display());
        }
        text.push('\n');
    }
    if pairs.len() > 6 {
        text += &format!("...và {} mục khác\n", pairs.len() - 6);
    }
    let dialog = dialogs::Dialog {
        title: "Có việc chưa làm xong",
        text: text.trim_end(),
        buttons: &["Mở thư mục", "Đóng"],
        is_warning: true,
        ..Default::default()
    };
    if dialog.show(ui.window).0 == Some(0)
        && let Some((_, (from, _))) = pairs.first()
        && let Some(folder) = from.parent()
    {
        with(|app| app.new_tab(folder.to_owned()));
    }
}

/// Đổi tên sau khi ô gõ tên đã đóng hẳn.
pub fn finish_rename() {
    let Some((ui, Some((target, name)))) = with(|app| (app.ui, app.renaming.take())) else {
        return;
    };
    let old = target
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let old = old.unwrap_or_default();
    if name == old {
        return;
    }
    if let Some(problem) = names::problem(&name) {
        dialogs::info(ui.window, "Không đặt được tên này", problem);
        return;
    }
    let (before, after) = (
        names::split(&old, target.is_dir).1,
        names::split(&name, target.is_dir).1,
    );
    if !before.eq_ignore_ascii_case(after) {
        let title = format!("Đổi đuôi file từ “{before}” thành “{after}”?");
        let text = "Đuôi file cho Windows biết mở bằng app nào. Đổi đuôi không làm đổi nội dung, nhưng \
                    file có thể không mở được nữa.";
        if !dialogs::confirm(ui.window, &title, text, "Đổi đuôi", "Không") {
            return;
        }
    }
    with(|app| app.submit(Job::Rename(target, name), 0));
}

fn begin_edit(row: usize, window: HWND) -> bool {
    let Some((target, _)) = list::at(row) else {
        return false;
    };
    if target.path.to_str().is_none_or(names::is_misread) {
        with(|app| app.say("Windows đọc sai tên này nên không đổi tên được ở đây."));
        return false;
    }
    let allowed = with(|app| {
        let ready = app.folder() == list::folder();
        if ready {
            app.editing = Some(target);
        }
        ready
    });
    if allowed == Some(true) {
        // SAFETY: gửi tới cửa sổ của luồng này.
        let _ = unsafe { PostMessageW(Some(window), WM_SELECT_STEM, WPARAM(row), LPARAM(0)) };
        return true;
    }
    false
}

/// Bỏ ô đang gõ tên trước khi làm việc khác. Phải gọi khi không mượn `APP`, vì danh sách báo lại
/// ngay là ô đã đóng.
fn cancel_edit(ui: Ui) {
    if send(ui.list, LVM_GETEDITCONTROL, 0, 0) != 0 {
        send(ui.list, LVM_CANCELEDITLABEL, 0, 0);
    }
}

fn tab_under_mouse(ui: Ui) -> usize {
    let mut info = TCHITTESTINFO::default();
    let mut point = POINT::default();
    // SAFETY: `point` là biến cục bộ.
    unsafe {
        let _ = GetCursorPos(&mut point);
        let _ = ScreenToClient(ui.tabs, &mut point);
    }
    info.pt = point;
    send(ui.tabs, TCM_HITTEST, 0, &raw mut info as isize) as usize
}

pub fn close_tab_under_mouse() {
    if let Some(ui) = ui() {
        let index = tab_under_mouse(ui);
        with(|app| app.close_tab(index));
    }
}

/// WM_NOTIFY. `None` là để Windows xử lý.
pub fn notify(header: &NMHDR, lparam: LPARAM) -> Option<isize> {
    let code = header.code;
    if matches!(header.idFrom, ID_TABS | ID_PLACES)
        && matches!(code, TCN_SELCHANGE | NM_CLICK | NM_RETURN | NM_RCLICK)
    {
        cancel_edit(ui()?);
    }
    match header.idFrom {
        ID_LIST => match code {
            LVN_GETDISPINFOW => {
                // SAFETY: LVN_GETDISPINFOW luôn đi với NMLVDISPINFOW.
                list::fill(unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) });
            }
            LVN_ODFINDITEMW => {
                // SAFETY: LVN_ODFINDITEMW luôn đi với NMLVFINDITEMW.
                return Some(list::find(unsafe { &*(lparam.0 as *const NMLVFINDITEMW) }));
            }
            LVN_ITEMCHANGED => {
                // SAFETY: LVN_ITEMCHANGED luôn đi với NMLISTVIEW.
                let info = unsafe { &*(lparam.0 as *const NMLISTVIEW) };
                if info.uChanged.contains(LVIF_STATE) {
                    list::selection_changed(parent(header));
                }
            }
            LVN_ODSTATECHANGED => list::selection_changed(parent(header)),
            LVN_COLUMNCLICK => {
                // SAFETY: LVN_COLUMNCLICK luôn đi với NMLISTVIEW.
                let column = unsafe { (*(lparam.0 as *const NMLISTVIEW)).iSubItem };
                with(|app| app.sort_by(column as usize));
            }
            NM_DBLCLK => run(Command::Open),
            LVN_BEGINLABELEDITW => {
                // SAFETY: LVN_BEGINLABELEDITW luôn đi với NMLVDISPINFOW.
                let row = unsafe { (*(lparam.0 as *const NMLVDISPINFOW)).item.iItem };
                let allowed = begin_edit(row as usize, parent(header));
                return Some(isize::from(!allowed));
            }
            LVN_ENDLABELEDITW => {
                // SAFETY: LVN_ENDLABELEDITW luôn đi với NMLVDISPINFOW; chuỗi kết thúc bằng 0.
                let text = unsafe {
                    let item = &(*(lparam.0 as *const NMLVDISPINFOW)).item;
                    (!item.pszText.is_null())
                        .then(|| item.pszText.to_string().ok())
                        .flatten()
                };
                end_edit(text, parent(header));
            }
            _ => return None,
        },
        ID_TABS => match code {
            TCN_SELCHANGE => {
                with(|app| {
                    let index = send(app.ui.tabs, TCM_GETCURSEL, 0, 0) as usize;
                    if index == app.tabs.len() {
                        app.active = index - 1;
                        app.new_tab(app.folder());
                    } else {
                        app.switch_tab(index);
                    }
                    app.ui.focus_list();
                });
            }
            NM_RCLICK => {
                let ui = ui()?;
                let index = tab_under_mouse(ui);
                let is_tab = with(|app| index < app.tabs.len()) == Some(true);
                if is_tab && menus::asks_to_close(ui.window) {
                    with(|app| app.close_tab(index));
                }
            }
            _ => return None,
        },
        ID_PLACES => match code {
            NM_CLICK | NM_RETURN => {
                let ui = ui()?;
                let index = if code == NM_CLICK {
                    places::under_mouse(ui)
                } else {
                    places::chosen(ui)
                };
                with(|app| {
                    let path = app.places.get(index).and_then(|place| place.path.clone());
                    if let Some(path) = path.filter(|path| *path != app.folder()) {
                        app.go(path);
                    }
                });
                return Some(isize::from(code == NM_RETURN));
            }
            _ => return None,
        },
        _ => return None,
    }
    Some(0)
}

fn parent(header: &NMHDR) -> HWND {
    use windows::Win32::UI::WindowsAndMessaging::GetParent;
    // SAFETY: control đang gửi thông điệp nên còn sống.
    unsafe { GetParent(header.hwndFrom) }.unwrap_or_default()
}

fn end_edit(text: Option<String>, window: HWND) {
    with(|app| {
        let target = app.editing.take();
        app.renaming = target.zip(text);
        if app.stale {
            app.load();
        }
    });
    // SAFETY: gửi tới cửa sổ của luồng này.
    let _ = unsafe { PostMessageW(Some(window), WM_RENAME, WPARAM(0), LPARAM(0)) };
}
