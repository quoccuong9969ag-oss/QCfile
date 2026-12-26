//! Phím tắt, menu chuột phải và menu chính. Mọi lệnh đi qua `actions::run`.

use std::path::Path;

use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        UI::{
            Controls::{LVIR_BOUNDS, LVM_GETITEMRECT, LVM_GETNEXTITEM, LVNI_FOCUSED},
            Input::KeyboardAndMouse::{
                GetKeyState, VIRTUAL_KEY, VK_ADD, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
                VK_ESCAPE, VK_F2, VK_F5, VK_LEFT, VK_MENU, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN,
                VK_RIGHT, VK_SHIFT, VK_SUBTRACT, VK_TAB, VK_UP,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DeleteMenu, DestroyMenu, EN_CHANGE, EN_KILLFOCUS,
                GetClientRect, GetCursorPos, GetMenuItemCount, GetParent, GetWindowRect, HMENU,
                MF_BYPOSITION, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG,
                PostMessageW, SetMenuDefaultItem, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN,
                TPM_RIGHTBUTTON, TRACK_POPUP_MENU_FLAGS, TrackPopupMenu, WM_KEYDOWN, WM_MBUTTONUP,
                WM_MOUSEWHEEL, WM_SYSKEYDOWN,
            },
        },
    },
    core::{HSTRING, PCWSTR},
};

use crate::model::{
    drag::{Action, Allowed},
    place,
};

use super::{
    WM_ADDRESS_LEFT, actions, clipboard, columns,
    controls::{ID_ADDRESS, ID_BANNER, ID_FILTER, Ui, send},
    crumbs, list, look, notify, places,
    shell_menu::{self, Shape},
    theme, with,
};

macro_rules! commands {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u16)]
        pub enum Command { $($name),* }
        impl Command {
            const ALL: &[Self] = &[$(Self::$name),*];
            /// Mã của lệnh trong WM_COMMAND và menu.
            pub const fn id(self) -> usize { self as usize + 100 }
            pub fn from_id(id: usize) -> Option<Self> {
                Self::ALL.iter().copied().find(|command| command.id() == id)
            }
        }
    };
}

commands! {
    Back, Forward, Up, Menu, Open, OpenWith, OpenInTab, Refresh, GoToAddress, FocusAddress,
    FocusFilter, LeaveFilter, NewTab, CloseTab, NextTab, PreviousTab, NextControl,
    Cut, Copy, Paste, Rename, Recycle, DeleteForever, Undo, Redo, NewFolder, Zip, Unzip,
    CopyPath, Properties, Pin, SelectAll, Stop,
    ShowHidden, Sandbox, PickSandbox, ShowJournal, ClearJournal, About,
    OpenPlace, IconsSmall, IconsMedium, IconsLarge, IconsBigger, ShellMenu, IconsSmaller,
    IconsGrid, IconsBigGrid, FindMenu, Preview, Restore, EmptyBin,
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: hàm không có điều kiện gì.
    unsafe { GetKeyState(key.0.into()) < 0 }
}

/// Phím tắt. Ô đang gõ chữ giữ các phím sửa chữ của nó.
pub fn shortcut(ui: Ui, message: &MSG) -> bool {
    if message.message == WM_MBUTTONUP && message.hwnd == ui.tabs {
        notify::close_tab_under_mouse();
        return true;
    }
    if message.message == WM_MOUSEWHEEL && message.hwnd == ui.list && is_down(VK_CONTROL) {
        // Nửa trên của `wParam` là chiều lăn; số dương là lăn lên.
        let is_up = (message.wParam.0 >> 16) as i16 > 0;
        actions::run(if is_up {
            Command::IconsBigger
        } else {
            Command::IconsSmaller
        });
        return true;
    }
    if message.message != WM_KEYDOWN && message.message != WM_SYSKEYDOWN {
        return false;
    }
    let focus = message.hwnd;
    let in_input = focus == ui.address || focus == ui.filter;
    // SAFETY: chỉ hỏi cửa sổ cha.
    let parent = unsafe { GetParent(focus) }.unwrap_or_default();
    if focus != ui.window && parent != ui.window && parent != ui.preview {
        return false; // Ô đổi tên tại chỗ nằm trong danh sách, hoặc cửa sổ khác.
    }
    let key = VIRTUAL_KEY(message.wParam.0 as u16);
    let letter = u8::try_from(key.0).map_or(' ', char::from);
    let (control, shift, alt) = (is_down(VK_CONTROL), is_down(VK_SHIFT), is_down(VK_MENU));
    let command = match (control, shift, alt) {
        // AltGr trên vài bàn phím là Ctrl+Alt: để nguyên cho việc gõ chữ.
        (true, _, true) => return false,
        (false, false, true) => match key {
            VK_LEFT => Command::Back,
            VK_RIGHT => Command::Forward,
            VK_UP => Command::Up,
            VK_RETURN if !in_input => Command::Properties,
            _ if letter == 'P' => Command::Preview,
            _ => return false,
        },
        (true, _, false) if key == VK_TAB => {
            if shift {
                Command::PreviousTab
            } else {
                Command::NextTab
            }
        }
        (true, _, false) if key == VK_OEM_PLUS || key == VK_ADD => Command::IconsBigger,
        (true, _, false) if key == VK_OEM_MINUS || key == VK_SUBTRACT => Command::IconsSmaller,
        (true, false, false) => match letter {
            'T' => Command::NewTab,
            'W' => Command::CloseTab,
            'L' => Command::FocusAddress,
            'F' => Command::FocusFilter,
            'H' if !in_input => Command::ShowHidden,
            'C' if focus == ui.list => Command::Copy,
            'X' if focus == ui.list => Command::Cut,
            'V' if focus == ui.list => Command::Paste,
            'Z' if !in_input => Command::Undo,
            'Y' if !in_input => Command::Redo,
            'A' if focus == ui.list => Command::SelectAll,
            _ => return false,
        },
        (true, true, false) => match letter {
            'N' => Command::NewFolder,
            _ => return false,
        },
        (false, _, false) => match key {
            VK_RETURN if focus == ui.address => Command::GoToAddress,
            VK_RETURN | VK_DOWN if focus == ui.filter => Command::LeaveFilter,
            VK_RETURN if focus == ui.list => Command::Open,
            VK_ESCAPE => Command::Stop,
            VK_F5 => Command::Refresh,
            VK_TAB => Command::NextControl,
            VK_BACK if focus == ui.list => Command::Up,
            VK_F2 if focus == ui.list => Command::Rename,
            VK_DELETE if focus == ui.list && shift => Command::DeleteForever,
            VK_DELETE if focus == ui.list => Command::Recycle,
            _ => return false,
        },
        _ => return false,
    };
    // Giữ phím thì chỉ lặp lại các phím đi lại, không lặp lệnh sửa file.
    let is_repeat = message.lParam.0 & (1 << 30) != 0;
    if !is_repeat || matches!(command, Command::NextControl | Command::NextTab) {
        actions::run(command);
    }
    true
}

/// WM_COMMAND: nút bấm, dải chế độ thử, ô lọc.
pub fn command_message(window: HWND, wparam: WPARAM) {
    let (id, code) = (wparam.0 & 0xFFFF, (wparam.0 >> 16) as u32);
    if id == ID_FILTER && code == EN_CHANGE {
        if let Some(ui) = actions::ui() {
            theme::hint_changed(ui);
        }
        actions::filter_changed();
    } else if id == ID_ADDRESS && code == EN_KILLFOCUS {
        // Con trỏ gõ rời đi trong lúc `APP` có thể đang được mượn: để lượt tin sau xử lý.
        // SAFETY: gửi tới cửa sổ của luồng này.
        let _ = unsafe { PostMessageW(Some(window), WM_ADDRESS_LEFT, WPARAM(0), LPARAM(0)) };
    } else if code == 0 && crumbs::is_crumb(id) {
        if let Some(ui) = actions::ui() {
            crumbs::clicked(ui, id);
        }
    } else if id == ID_BANNER && code == 0 {
        actions::run(Command::PickSandbox);
    } else if code == 0
        && let Some(command) = Command::from_id(id)
    {
        actions::run(command);
        if matches!(command, Command::Back | Command::Forward | Command::Up) {
            with(|app| app.ui.focus_list());
        }
    }
}

pub struct Popup(pub HMENU);

impl Popup {
    pub fn new() -> Option<Self> {
        // SAFETY: hủy ở `drop`.
        unsafe { CreatePopupMenu() }.ok().map(Self)
    }
    fn add(&self, command: Command, text: &str, enabled: bool) {
        self.add_checked(command, text, enabled, false);
    }
    pub fn add_checked(&self, command: Command, text: &str, enabled: bool, checked: bool) {
        self.add_id(command.id(), text, enabled, checked);
    }
    pub fn add_id(&self, id: usize, text: &str, enabled: bool, checked: bool) {
        let mut flags = MF_STRING;
        if !enabled {
            flags |= MF_GRAYED;
        }
        if checked {
            flags |= MF_CHECKED;
        }
        // Dấu & trong tên thư mục không phải phím tắt.
        // SAFETY: menu còn sống; chuỗi sống tới hết câu lệnh.
        let _ = unsafe { AppendMenuW(self.0, flags, id, &HSTRING::from(text)) };
    }
    /// Gắn menu con; menu cha hủy thì menu con hủy theo.
    pub fn add_menu(&self, text: &str, menu: Self) {
        // SAFETY: hai menu còn sống; chuỗi sống tới hết câu lệnh.
        let added =
            unsafe { AppendMenuW(self.0, MF_POPUP, menu.0.0 as usize, &HSTRING::from(text)) };
        if added.is_ok() {
            std::mem::forget(menu);
        }
    }
    pub fn line(&self) {
        // SAFETY: menu còn sống.
        let _ = unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, PCWSTR::null()) };
    }
    fn show(&self, window: HWND, at: POINT) -> Option<Command> {
        Command::from_id(self.show_id(window, at) as usize)
    }
    /// Mã của mục được chọn, 0 là không chọn.
    pub fn show_id(&self, window: HWND, at: POINT) -> u32 {
        self.track(window, at, TPM_LEFTALIGN)
    }
    fn len(&self) -> u32 {
        // SAFETY: menu còn sống.
        unsafe { GetMenuItemCount(Some(self.0)) }.max(0) as u32
    }
    fn track(&self, window: HWND, at: POINT, align: TRACK_POPUP_MENU_FLAGS) -> u32 {
        // SAFETY: menu và cửa sổ còn sống.
        let id = unsafe {
            TrackPopupMenu(
                self.0,
                align | TPM_RETURNCMD | TPM_RIGHTBUTTON,
                at.x,
                at.y,
                None,
                window,
                None,
            )
        };
        id.0 as u32
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: menu do CreatePopupMenu tạo, hủy đúng một lần.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

pub fn context(control: HWND, lparam: LPARAM) {
    let Some(ui) = with(|app| app.ui) else {
        return;
    };
    let from_keyboard = lparam.0 == -1;
    let at = if from_keyboard {
        keyboard_place(ui, control)
    } else {
        POINT {
            x: i32::from(lparam.0 as i16),
            y: i32::from((lparam.0 >> 16) as i16),
        }
    };
    if control == columns::header(ui) {
        look::header_menu(ui.window, at);
    } else if control == ui.list {
        match with(|app| app.folder()) {
            Some(folder) if place::is_virtual(&folder) => virtual_menu(ui, at, &folder),
            _ => shell_menu::open(ui, at, shape(ui)),
        }
    } else if control == ui.places {
        let index = if from_keyboard {
            places::chosen(ui)
        } else {
            places::under_mouse(ui)
        };
        place_menu(ui, at, index);
    }
}

fn keyboard_place(ui: Ui, control: HWND) -> POINT {
    let mut area = RECT::default();
    let mut at = POINT { x: 40, y: 40 };
    // SAFETY: các biến cục bộ; control còn sống.
    unsafe {
        if control == ui.list {
            let row = send(ui.list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
            area.left = LVIR_BOUNDS as i32;
            if row >= 0
                && send(
                    ui.list,
                    LVM_GETITEMRECT,
                    row as usize,
                    &raw mut area as isize,
                ) != 0
            {
                let mut inside = RECT::default();
                let _ = GetClientRect(control, &mut inside);
                at.y = area.bottom.clamp(0, inside.bottom);
            }
        }
        let _ = ClientToScreen(control, &mut at);
    }
    at
}

/// Đang bấm chuột phải vào cái gì.
pub fn shape(ui: Ui) -> Shape {
    let chosen = list::selected(ui);
    let mut flags = 0;
    if is_down(VK_SHIFT) {
        flags |= Shape::EXTENDED;
    }
    if !chosen.is_empty() {
        flags |= Shape::ANY;
    }
    if let [(_, entry)] = &chosen[..] {
        flags |= Shape::ONE;
        if entry.is_dir() {
            flags |= Shape::FOLDER;
        } else if entry.extension() == "zip" {
            flags |= Shape::ZIP;
        }
        if !entry.place().is_empty() {
            flags |= Shape::DEEP;
        }
    }
    Shape(flags)
}

/// Menu của danh sách và chỗ chèn các mục của Windows.
pub fn list_popup(shape: Shape) -> Option<(Popup, u32)> {
    let menu = Popup::new()?;
    let place;
    if !shape.has(Shape::ANY) {
        menu.add(Command::Paste, "Dán\tCtrl+V", clipboard::has_files());
        menu.add(Command::NewFolder, "Thư mục mới\tCtrl+Shift+N", true);
        menu.line();
        place = menu.len();
        menu.line();
        menu.add(Command::Pin, "Ghim thư mục này", true);
        menu.add(Command::CopyPath, "Chép đường dẫn", true);
        menu.add(Command::Refresh, "Đọc lại\tF5", true);
        menu.add(Command::Properties, "Thuộc tính", true);
    } else {
        let one = shape.has(Shape::ONE);
        menu.add(Command::Open, "Mở\tEnter", true);
        if shape.has(Shape::FOLDER) {
            menu.add(Command::OpenInTab, "Mở trong tab mới", true);
            menu.add(Command::Pin, "Ghim", true);
        } else {
            menu.add(Command::OpenWith, "Mở bằng...", one);
        }
        if shape.has(Shape::DEEP) {
            menu.add(Command::OpenPlace, "Mở thư mục chứa mục này", true);
        }
        menu.line();
        place = menu.len();
        menu.line();
        menu.add(Command::Cut, "Cắt\tCtrl+X", true);
        menu.add(Command::Copy, "Chép\tCtrl+C", true);
        menu.add(
            Command::Paste,
            "Dán vào thư mục đang xem\tCtrl+V",
            clipboard::has_files(),
        );
        menu.line();
        menu.add(Command::Zip, "Nén thành ZIP", true);
        if shape.has(Shape::ZIP) {
            menu.add(Command::Unzip, "Giải nén ra thư mục mới", true);
        }
        menu.line();
        menu.add(
            Command::Rename,
            if one {
                "Đổi tên\tF2"
            } else {
                "Đổi tên nhiều mục...\tF2"
            },
            true,
        );
        menu.add(Command::Recycle, "Xóa vào Thùng rác\tDelete", true);
        menu.line();
        menu.add(Command::CopyPath, "Chép đường dẫn", true);
        if one {
            menu.add(Command::Properties, "Thuộc tính\tAlt+Enter", true);
        }
    }
    Some((menu, place))
}

/// Việc xảy ra khi bấm đúp thì in đậm.
pub fn set_default(menu: &Popup, shape: Shape) {
    if shape.has(Shape::ANY) {
        // SAFETY: menu còn sống.
        let _ = unsafe { SetMenuDefaultItem(menu.0, Command::Open.id() as u32, 0) };
    }
}

/// Menu chỉ có các lệnh của QCfile.
pub fn show_plain(ui: Ui, at: POINT, shape: Shape) {
    let Some((menu, place)) = list_popup(shape) else {
        return;
    };
    // Không có mục của Windows thì hai vạch ngăn đứng liền nhau.
    // SAFETY: menu còn sống; `place` là vị trí của vạch thứ hai.
    let _ = unsafe { DeleteMenu(menu.0, place, MF_BYPOSITION) };
    set_default(&menu, shape);
    if let Some(command) = menu.show(ui.window, at) {
        actions::run(command);
    }
}

/// Menu trong This PC và Thùng rác.
fn virtual_menu(ui: Ui, at: POINT, folder: &Path) {
    let Some(menu) = Popup::new() else {
        return;
    };
    let shape = shape(ui);
    let (any, one) = (shape.has(Shape::ANY), shape.has(Shape::ONE));
    if place::is_bin(folder) {
        if any {
            menu.add(Command::Restore, "Khôi phục về chỗ cũ", true);
            menu.add(Command::DeleteForever, "Xóa hẳn...\tDelete", true);
            menu.line();
        }
        menu.add(
            Command::EmptyBin,
            "Dọn sạch Thùng rác...",
            !list::is_empty(),
        );
    } else if one {
        menu.add(Command::Open, "Mở\tEnter", true);
        menu.add(Command::OpenInTab, "Mở trong tab mới", true);
        menu.add(Command::Pin, "Ghim", true);
    }
    if one {
        menu.add(Command::Properties, "Thuộc tính\tAlt+Enter", true);
    }
    if !any {
        menu.add(Command::Refresh, "Đọc lại\tF5", true);
    }
    if let Some(command) = menu.show(ui.window, at) {
        actions::run(command);
    }
}

fn place_menu(ui: Ui, at: POINT, index: usize) {
    let place = with(|app| app.places.get(index).cloned()).flatten();
    let Some((place, path)) = place.and_then(|place| Some((place.clone(), place.path?))) else {
        return;
    };
    let Some(menu) = Popup::new() else {
        return;
    };
    menu.add(Command::OpenInTab, "Mở trong tab mới", true);
    if place::is_bin(&path) {
        menu.add(Command::EmptyBin, "Dọn sạch Thùng rác...", true);
    } else if !place::is_virtual(&path) {
        let text = if place.pinned { "Bỏ ghim" } else { "Ghim" };
        menu.add(Command::Pin, text, true);
    }
    match menu.show(ui.window, at) {
        Some(Command::OpenInTab) => {
            with(|app| app.new_tab(path));
        }
        Some(Command::Pin) => {
            with(|app| app.pin(&path, !place.pinned));
        }
        Some(Command::EmptyBin) => actions::run(Command::EmptyBin),
        _ => {}
    }
}

/// Menu của nút Menu.
pub fn main_menu() {
    let state = with(|app| {
        (
            app.ui,
            app.settings.show_hidden,
            app.settings.sandbox_on,
            app.settings.shell_menu,
            app.undo.clone(),
            app.redo.clone(),
        )
    });
    let (Some((ui, hidden, sandbox, shell_menu, undo, redo)), Some(menu)) = (state, Popup::new())
    else {
        return;
    };
    let named = |verb: &str, what: &Option<String>, key: &str| {
        what.as_ref().map_or(format!("{verb}\t{key}"), |what| {
            format!("{verb}: {what}\t{key}")
        })
    };
    menu.add(
        Command::Undo,
        &named("Hoàn tác", &undo, "Ctrl+Z"),
        undo.is_some(),
    );
    menu.add(
        Command::Redo,
        &named("Làm lại", &redo, "Ctrl+Y"),
        redo.is_some(),
    );
    menu.add(Command::NewFolder, "Thư mục mới\tCtrl+Shift+N", true);
    menu.line();
    menu.add_checked(Command::ShowHidden, "Hiện file ẩn\tCtrl+H", true, hidden);
    with(|app| look::add_views(&menu, app));
    // Ở chế độ thử thì các mục của Windows tắt, vì chúng sửa được file ở mọi nơi.
    menu.add_checked(
        Command::ShellMenu,
        "Chuột phải có mục của Windows",
        !sandbox,
        shell_menu && !sandbox,
    );
    menu.add_checked(Command::Sandbox, "Chế độ thử", true, sandbox);
    menu.add(Command::PickSandbox, "Chọn thư mục thử...", sandbox);
    menu.line();
    menu.add(Command::ShowJournal, "Xem nhật ký", true);
    menu.add(Command::ClearJournal, "Xóa nhật ký...", true);
    menu.add(Command::About, "Giới thiệu", true);
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ.
    let _ = unsafe { GetWindowRect(ui.menu, &mut area) };
    let at = POINT {
        x: area.right,
        y: area.bottom,
    };
    look::picked(menu.track(ui.window, at, TPM_RIGHTALIGN) as usize);
}

/// Thả bằng nút chuột phải: hỏi chép hay chuyển. `None` là hủy.
pub fn asks_drop(window: HWND, at: POINT, allowed: Allowed) -> Option<Action> {
    let menu = Popup::new()?;
    menu.add(Command::Copy, "Chép vào đây", allowed.can_copy);
    menu.add(Command::Cut, "Chuyển vào đây", allowed.can_move);
    menu.line();
    menu.add(Command::Stop, "Hủy", true);
    match menu.show(window, at)? {
        Command::Copy => Some(Action::Copy),
        Command::Cut => Some(Action::Move),
        _ => None,
    }
}

/// Menu của một tab; trả lời `true` là đóng tab.
pub fn asks_to_close(window: HWND) -> bool {
    let mut at = POINT::default();
    // SAFETY: `at` là biến cục bộ.
    let _ = unsafe { GetCursorPos(&mut at) };
    let Some(menu) = Popup::new() else {
        return false;
    };
    menu.add(Command::CloseTab, "Đóng tab\tCtrl+W", true);
    menu.show(window, at) == Some(Command::CloseTab)
}
