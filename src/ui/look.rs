//! Các menu chọn cách xem (kiểu xem, cột, nhóm) và điều kiện tìm.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

use super::{
    App, actions, list,
    menus::{Command, Popup},
    with,
};
use crate::model::{
    entry::Column,
    place,
    settings::IconSize,
    view::{Big, Find, Type, When},
};

/// Mã của các mục không phải lệnh. Lệnh của app dùng các số nhỏ hơn.
const COLUMN: usize = 3000;
const GROUP: usize = 3100;
const NO_GROUP: usize = 3199;
const CONTENT: usize = 3200;
const WHEN: usize = 3210;
const BIG: usize = 3230;
const KIND: usize = 3250;
const CLEAR: usize = 3299;

fn views(icons: IconSize) -> Option<Popup> {
    let menu = Popup::new()?;
    for (command, name, size) in [
        (Command::IconsSmall, "Danh sách, icon nhỏ", IconSize::Small),
        (
            Command::IconsMedium,
            "Danh sách, icon vừa",
            IconSize::Medium,
        ),
        (Command::IconsLarge, "Danh sách, icon lớn", IconSize::Large),
        (Command::IconsGrid, "Lưới, hình vừa", IconSize::Grid),
        (Command::IconsBigGrid, "Lưới, hình lớn", IconSize::BigGrid),
    ] {
        menu.add_checked(command, name, true, size == icons);
    }
    Some(menu)
}

pub fn columns(app: &App) -> Option<Popup> {
    let menu = Popup::new()?;
    for column in Column::CHOICES {
        let shown = app.settings.shown[column as usize];
        menu.add_id(COLUMN + column as usize, column.label(), true, shown);
    }
    Some(menu)
}

fn groups(group: Option<Column>) -> Option<Popup> {
    let menu = Popup::new()?;
    menu.add_id(NO_GROUP, "Không chia nhóm", true, group.is_none());
    menu.line();
    for column in Column::GROUPS {
        let chosen = group == Some(column);
        menu.add_id(GROUP + column as usize, column.label(), true, chosen);
    }
    Some(menu)
}

/// Thêm các menu con về cách xem vào menu chính.
pub fn add_views(menu: &Popup, app: &App) {
    let is_flat = place::is_virtual(&app.folder());
    let is_grid = app.settings.icons.tile().is_some();
    if let Some(views) = views(app.settings.icons) {
        menu.add_menu("Kiểu xem (Ctrl + lăn chuột)", views);
    }
    if let Some(columns) = columns(app).filter(|_| !is_flat && !is_grid) {
        menu.add_menu("Cột", columns);
    }
    if let Some(groups) = groups(app.settings.group).filter(|_| !is_flat && !is_grid) {
        menu.add_menu("Chia nhóm theo", groups);
    }
    menu.add_checked(
        Command::Preview,
        "Khung xem trước\tAlt+P",
        true,
        app.settings.preview,
    );
}

/// Bấm chuột phải vào đầu cột.
pub fn header_menu(window: HWND, at: POINT) {
    let menu = with(|app| (!place::is_virtual(&app.folder())).then(|| columns(app)));
    if let Some(menu) = menu.flatten().flatten() {
        picked(menu.show_id(window, at) as usize);
    }
}

/// Menu của nút "Lọc".
pub fn find_menu() {
    let Some((ui, find, is_flat)) = with(|app| {
        let is_flat = place::is_virtual(&app.folder());
        (app.ui, app.tab().find, is_flat)
    }) else {
        return;
    };
    let Some(menu) = Popup::new() else {
        return;
    };
    menu.add_id(
        CONTENT,
        "Tìm cả trong nội dung file",
        !is_flat,
        find.content,
    );
    menu.line();
    let any = "Bất kỳ";
    if let (Some(kinds), Some(whens), Some(sizes)) = (Popup::new(), Popup::new(), Popup::new()) {
        // Mã đầu mỗi nhóm là "bất kỳ", các mã sau là từng lựa chọn.
        kinds.add_id(KIND, any, true, find.kind.is_none());
        for (index, kind) in Type::ALL.iter().enumerate() {
            let chosen = find.kind == Some(*kind);
            kinds.add_id(KIND + 1 + index, kind.label(), true, chosen);
        }
        whens.add_id(WHEN, any, true, find.when.is_none());
        for (index, when) in When::ALL.iter().enumerate() {
            let chosen = find.when == Some(*when);
            whens.add_id(WHEN + 1 + index, when.label(), true, chosen);
        }
        sizes.add_id(BIG, any, true, find.big.is_none());
        for (index, big) in Big::ALL.iter().enumerate() {
            let chosen = find.big == Some(*big);
            sizes.add_id(BIG + 1 + index, big.label(), true, chosen);
        }
        let titled = |name: &str, chosen: Option<&str>| match chosen {
            Some(chosen) => format!("{name}: {chosen}"),
            None => name.to_owned(),
        };
        menu.add_menu(&titled("Loại", find.kind.map(Type::label)), kinds);
        menu.add_menu(&titled("Ngày sửa", find.when.map(When::label)), whens);
        menu.add_menu(&titled("Cỡ", find.big.map(Big::label)), sizes);
    }
    menu.line();
    menu.add_id(CLEAR, "Bỏ mọi điều kiện", find != Find::default(), false);
    let mut area = RECT::default();
    // SAFETY: `area` là biến cục bộ.
    let _ = unsafe { GetWindowRect(ui.find, &mut area) };
    let at = POINT {
        x: area.left,
        y: area.bottom,
    };
    picked(menu.show_id(ui.window, at) as usize);
}

/// Làm theo mục vừa chọn trong các menu ở trên. Mã của lệnh thường thì chạy lệnh đó.
pub fn picked(id: usize) {
    if let Some(command) = Command::from_id(id) {
        return actions::run(command);
    }
    let column = |from: usize| Column::ALL.get(id - from).copied();
    match id {
        COLUMN..GROUP => {
            if let Some(column) = column(COLUMN) {
                with(|app| app.toggle_column(column));
            }
        }
        NO_GROUP => _ = with(|app| app.group_by(None)),
        GROUP..NO_GROUP => _ = with(|app| app.group_by(column(GROUP))),
        CONTENT..=CLEAR => change_find(id),
        _ => {}
    }
}

fn change_find(id: usize) {
    with(|app| {
        let find = &mut app.tabs[app.active].find;
        match id {
            CONTENT => find.content = !find.content,
            CLEAR => *find = Find::default(),
            KIND..CLEAR => find.kind = (id - KIND).checked_sub(1).map(|at| Type::ALL[at]),
            BIG..KIND => find.big = (id - BIG).checked_sub(1).map(|at| Big::ALL[at]),
            WHEN..BIG => find.when = (id - WHEN).checked_sub(1).map(|at| When::ALL[at]),
            _ => {}
        }
        let find = *find;
        app.ui.show_finding(find != Find::default());
        app.message.clear();
        list::rearrange(app.ui, &app.view());
        app.update_search();
        if find.content && !app.view().has_words() {
            app.say("Hãy gõ chữ cần tìm vào ô tìm, ít nhất 2 chữ.");
            let filter = app.ui.filter;
            app.ui.focus(filter);
        } else if !app.view().is_deep() {
            app.show_status();
        }
    });
}
