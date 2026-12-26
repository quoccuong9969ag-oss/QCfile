//! Các lệnh của người dùng. Hộp thoại và menu luôn mở khi không mượn `APP`.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command as Process,
};

use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::GetFocus};

use super::{
    App, batch,
    controls::{Ui, send, text_of},
    dialogs, list, look,
    menus::{self, Command},
    open::How,
    preview, sandbox, with,
};
use super::{
    notify::cancel_edit,
    opening::{copy, copy_path, go_to_address, open_one, open_selected, paste},
};
use crate::{
    model::{place, rules::outermost, settings::IconSize, view::Find},
    ops::{Job, Target, own},
    win::explain_io,
};

pub fn ui() -> Option<Ui> {
    with(|app| app.ui)
}

pub fn run(command: Command) {
    let Some(ui) = ui() else {
        return;
    };
    cancel_edit(ui);
    if let Some(reason) = with(|app| refusal(&app.folder(), command)).flatten() {
        with(|app| app.say(reason));
        return;
    }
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
                app.search.again = true;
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
        Command::OpenPlace => {
            if let [(target, _)] = &list::selected(ui)[..]
                && let (Some(folder), Some(name)) = (target.path.parent(), target.path.file_name())
            {
                with(|app| {
                    app.select_next = vec![name.to_owned()];
                    app.go(folder.to_owned());
                });
            }
        }
        Command::IconsSmall => set_icons(IconSize::Small),
        Command::IconsMedium => set_icons(IconSize::Medium),
        Command::IconsLarge => set_icons(IconSize::Large),
        Command::IconsGrid => set_icons(IconSize::Grid),
        Command::IconsBigGrid => set_icons(IconSize::BigGrid),
        Command::FindMenu => look::find_menu(),
        Command::Preview => preview::toggle(),
        Command::Restore => {
            let paths = binned(ui);
            if !paths.is_empty() {
                with(|app| app.submit(Job::Restore(paths), 0));
            }
        }
        Command::EmptyBin => _ = with(|app| app.submit(Job::EmptyBin, 0)),
        Command::Recycle | Command::DeleteForever
            if with(|app| place::is_bin(&app.folder())) == Some(true) =>
        {
            let paths = binned(ui);
            if !paths.is_empty() {
                with(|app| app.submit(Job::EraseBinned(paths), 0));
            }
        }
        Command::IconsBigger | Command::IconsSmaller => {
            let size = with(|app| app.settings.icons.step(command == Command::IconsBigger));
            if let Some(size) = size {
                set_icons(size);
            }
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
                match &targets(ui)[..] {
                    [] => {}
                    [_] => list::edit_focused(ui),
                    many => batch::open(ui, many),
                }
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
                // Kết quả tìm có thể nằm ở thư mục con: giải nén ngay cạnh file.
                let folder = target.path.parent().unwrap_or(&target.path).to_owned();
                with(|app| app.submit(Job::Unzip(target.path.clone(), folder), 0));
            }
        }
        Command::CopyPath => copy_path(ui),
        Command::Pin => {
            let path = match &list::selected(ui)[..] {
                [(target, entry)] if entry.is_dir() => Some(target.path.clone()),
                _ => with(|app| app.folder()),
            };
            if let Some(path) = path.filter(|path| !place::is_virtual(path)) {
                with(|app| app.pin(&path, true));
            }
        }
        Command::SelectAll => list::select_all(ui),
        Command::Stop => stop(ui),
        Command::ShellMenu => {
            with(|app| app.settings.shell_menu = !app.settings.shell_menu);
        }
        Command::ShowHidden => {
            with(|app| {
                app.settings.show_hidden = !app.settings.show_hidden;
                list::rearrange(app.ui, &app.view());
                app.update_search();
                app.rebuild_places();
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

/// Lý do một lệnh không dùng được trong This PC hay Thùng rác.
fn refusal(folder: &Path, command: Command) -> Option<&'static str> {
    use Command::{
        Copy, Cut, DeleteForever, NewFolder, OpenInTab, OpenWith, Paste, Pin, Recycle, Rename,
        Unzip, Zip,
    };
    if place::is_computer(folder) {
        let edits = [
            Copy,
            Cut,
            DeleteForever,
            NewFolder,
            OpenWith,
            Paste,
            Recycle,
            Rename,
            Unzip,
            Zip,
        ];
        return edits
            .contains(&command)
            .then_some("This PC chỉ để xem các ổ đĩa. Hãy mở một ổ rồi làm trong đó.");
    }
    let edits = [
        Copy, Cut, NewFolder, OpenInTab, OpenWith, Paste, Pin, Rename, Unzip, Zip,
    ];
    (place::is_bin(folder) && edits.contains(&command))
        .then_some("Trong Thùng rác chỉ khôi phục, xóa hẳn hoặc dọn sạch được.")
}

/// Chỗ thật trên ổ đĩa của các mục đang chọn trong Thùng rác.
fn binned(ui: Ui) -> Vec<PathBuf> {
    let is_bin = place::is_bin(&list::folder());
    let chosen = list::selected(ui).into_iter().filter(|_| is_bin);
    chosen.map(|(target, _)| target.path).collect()
}

fn set_icons(size: IconSize) {
    with(|app| {
        if app.settings.icons != size {
            app.settings.icons = size;
            app.ui.set_icons(size);
            // Dạng lưới không có dòng tiêu đề của nhóm.
            list::rearrange(app.ui, &app.view());
        }
    });
}

/// Các mục sẽ bị lệnh sửa đụng tới. Danh sách trên màn hình chưa phải của thư mục đang mở thì
/// không trả về gì.
pub fn targets(ui: Ui) -> Vec<Target> {
    if with(|app| app.folder()) != Some(list::folder()) {
        with(|app| app.say("Thư mục đang được đọc, hãy thử lại sau giây lát."));
        return Vec::new();
    }
    let targets: Vec<Target> = list::selected(ui)
        .into_iter()
        .map(|(target, _)| target)
        .collect();
    // Tìm trong thư mục con có thể ra cả thư mục lẫn file bên trong nó.
    let paths: Vec<_> = targets
        .iter()
        .map(|target| target.path.to_string_lossy())
        .collect();
    let keep = outermost(&paths.iter().map(AsRef::as_ref).collect::<Vec<_>>());
    targets
        .into_iter()
        .zip(keep)
        .filter_map(|(target, keep)| keep.then_some(target))
        .collect()
}

/// Chế độ thử đang bật mà chưa có thư mục thử thì mời chọn.
pub fn can_edit(ui: Ui) -> bool {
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

pub fn pick_sandbox(ui: Ui) -> bool {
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

pub fn toggle_sandbox(ui: Ui) {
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

pub fn focus_input(ui: Ui, input: HWND) {
    use windows::Win32::UI::Controls::EM_SETSEL;
    if input == ui.address {
        ui.show_address_box(true);
    }
    ui.focus(input);
    send(input, EM_SETSEL, 0, -1);
}

pub fn next_control(ui: Ui) {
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

pub fn focus_input_or_control(ui: Ui, control: HWND) {
    if control == ui.address || control == ui.filter {
        focus_input(ui, control);
    } else {
        ui.focus(control);
    }
}

/// Esc: dừng việc đang chạy, hoặc bỏ lọc, hoặc quay về danh sách.
pub fn stop(ui: Ui) {
    with(|app| {
        if app.busy > 0 {
            app.worker.stop();
            app.say("Đang dừng...");
        } else if !app.tab().filter.is_empty() || app.tab().find != Find::default() {
            app.tabs[app.active].clear_filter();
            app.ui.set_filter("");
            app.ui.show_finding(false);
            app.message.clear();
            list::rearrange(app.ui, &app.view());
            app.update_search();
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
            list::forget_text();
            list::rearrange(app.ui, &app.view());
            app.update_search();
        }
    });
}

pub fn show_journal(ui: Ui) {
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
