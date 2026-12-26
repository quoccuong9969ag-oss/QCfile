//! Mở mục đang chọn, đi tới đường dẫn gõ tay, chép đường dẫn, cắt dán.

use std::{env, path::PathBuf};

use super::actions::{can_edit, targets};
use super::{
    clipboard,
    controls::{Ui, text_of},
    dialogs, home, list,
    open::{How, open},
    with,
};
use crate::{
    model::{names, place},
    ops::Job,
};

pub fn open_selected(ui: Ui) {
    const MANY: usize = 10;
    let chosen = list::selected(ui);
    if with(|app| place::is_bin(&app.folder())) != Some(false) {
        with(|app| app.say("Mục trong Thùng rác phải khôi phục trước rồi mới mở được."));
        return;
    }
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

pub fn open_path(ui: Ui, path: PathBuf, how: How) {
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

pub fn open_one(ui: Ui, how: How) {
    match &list::selected(ui)[..] {
        [(target, _)] => open_path(ui, target.path.clone(), how),
        [] if how == How::Properties => {
            if let Some(folder) = with(|app| app.folder()).filter(|path| !place::is_virtual(path)) {
                open_path(ui, folder, how);
            }
        }
        _ => {}
    }
}

/// Đường dẫn gõ vào ô địa chỉ: nhận dấu ngoặc kép, `%BIẾN%`, và đường dẫn tới file.
pub fn go_to_address(ui: Ui) {
    let typed = text_of(ui.address);
    if let Some(path) = place::named(&typed) {
        with(|app| {
            app.go(path);
            app.ui.focus_list();
        });
        return;
    }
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

pub fn expand(text: &str) -> String {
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

pub fn copy(ui: Ui, is_cut: bool) {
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

pub fn paste(ui: Ui) {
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

pub fn copy_path(ui: Ui) {
    let mut paths: Vec<PathBuf> = list::selected(ui)
        .into_iter()
        .map(|(target, _)| target.path)
        .collect();
    if paths.is_empty() {
        let folder = with(|app| app.folder());
        paths.extend(folder.filter(|path| !place::is_virtual(path)));
    }
    if paths.is_empty() {
        return;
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
