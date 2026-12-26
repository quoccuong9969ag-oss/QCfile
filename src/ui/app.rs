//! Trạng thái của cửa sổ: đọc thư mục, theo dõi, dòng trạng thái, lưu cài đặt.

use std::{
    path::{Path, PathBuf},
    thread,
    time::Instant,
};

use windows::Win32::{
    Foundation::HANDLE,
    Graphics::Gdi::{RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow},
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            DBT_DEVTYP_HANDLE, DEV_BROADCAST_HANDLE, GetWindowPlacement,
            REGISTER_NOTIFICATION_FLAGS, RegisterDeviceNotificationW, SW_SHOWMAXIMIZED,
            SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow,
            UnregisterDeviceNotification, WINDOWPLACEMENT,
        },
    },
};

use super::{App, Event, columns, controls, icons, list};
use crate::{
    list as folder_list,
    list::watch::Watch,
    model::{
        entry::{DIRECTORY, Entry, More},
        format,
        history::Tab,
        place,
        view::{Find, View},
    },
    ops::own,
    win::{
        days, explain,
        volume::{self, Drive},
    },
};

/// Các mục ở một nơi: thư mục, This PC hoặc Thùng rác. Chạy trên luồng riêng.
fn entries_of(folder: &Path) -> windows::core::Result<Vec<Entry>> {
    if !place::is_virtual(folder) {
        return folder_list::read(folder);
    }
    // SAFETY: bật COM cho luồng này, tắt lại khi xong.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = if place::is_bin(folder) {
        folder_list::bin::read()
    } else {
        Ok(volume::drives().iter().map(drive).collect())
    };
    if com {
        // SAFETY: đi cặp với lần bật thành công; mọi đối tượng COM đã bỏ.
        unsafe { CoUninitialize() };
    }
    result
}

fn drive(drive: &Drive) -> Entry {
    let root = drive.root.to_string_lossy();
    let letter = root.trim_end_matches('\\');
    let label = match &*drive.label {
        "" => "Ổ đĩa",
        label => label,
    };
    let entry = Entry::new(drive.root.clone().into(), DIRECTORY, drive.total, 0, 0);
    let mut entry = entry.titled(More {
        title: Some(format!("{label} ({letter})")),
        icon: Some(icons::drive(&root)),
        free: Some(drive.free.unwrap_or(0)),
        ..More::default()
    });
    // Xếp theo chữ cái ổ đĩa.
    entry.key = format!("{} {}", letter.to_lowercase(), entry.key);
    entry
}

impl App {
    pub fn first_show(&mut self) {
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
            self.ui.side = self.settings.side_width;
            self.ui.preview_side = self.settings.preview_side();
            self.fit_columns();
            self.ui.set_icons(self.settings.icons);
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
            // Đang mượn `APP` nên WM_SIZE và WM_DPICHANGED vừa tới bị bỏ qua: tự xếp lại ở đây.
            let shown_dpi = GetDpiForWindow(window) as i32;
            if shown_dpi != dpi {
                self.change_dpi(shown_dpi);
            }
            self.ui.layout();
            // Các phần vừa bị dời chỗ: vẽ lại cả viền.
            let _ = RedrawWindow(
                Some(window),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
            );
        }
        self.load();
        self.find_drives();
        self.ui.focus_list();
    }

    /// Màn hình khác độ phân giải: đổi cỡ chữ, cột và hình.
    pub fn change_dpi(&mut self, dpi: i32) {
        columns::remember(self.ui, &mut self.settings);
        self.ui.set_dpi(dpi);
        self.rebuild_columns();
        self.ui.set_icons(self.settings.icons);
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub fn folder(&self) -> PathBuf {
        self.tab().path().to_owned()
    }

    /// Đọc thư mục của tab đang xem ở luồng khác. Danh sách cũ vẫn hiện tới khi có danh sách mới.
    pub fn load(&mut self) {
        self.run += 1;
        self.stale = false;
        let (run, folder, mail) = (self.run, self.folder(), self.mail.clone());
        self.ui.set_address(&folder);
        self.ui.set_filter(&self.tab().filter.clone());
        self.ui.show_finding(self.tab().find != Find::default());
        self.ui.set_navigation(
            self.tab().can_go_back(),
            self.tab().can_go_forward(),
            place::parent(&folder).is_some(),
        );
        let _ = thread::Builder::new()
            .name("doc-thu-muc".into())
            .spawn(move || {
                let start = Instant::now();
                let result = entries_of(&folder).map_err(|error| explain(error.code()));
                let fallback = match &result {
                    Err(_) if !place::is_virtual(&folder) && !folder.is_dir() => folder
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

    pub fn listed(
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
        self.follow_branches(&folder, &entries);
        self.fit_columns();
        let names = std::mem::take(&mut self.select_next);
        list::show(self.ui, &folder, entries, &self.view(), &names);
        if self.search.again {
            self.search.select = names;
        }
        self.update_search();
        self.start_watch(&folder);
        self.read_details();
        self.show_status();
    }

    pub fn view(&self) -> View {
        let is_flat = place::is_virtual(&self.folder());
        View {
            filter: self.tab().filter.clone(),
            find: self.tab().find,
            show_hidden: self.settings.show_hidden,
            sort: self.settings.sort,
            group: self.settings.group.filter(|_| !is_flat),
            days: days(),
            is_flat,
        }
    }

    pub fn start_watch(&mut self, folder: &Path) {
        if self.watch.as_ref().is_some_and(|(path, ..)| path == folder) {
            return;
        }
        self.stop_watch();
        // Ổ tháo lắp và ổ mạng: không giữ handle, để rút ra được. Danh sách đọc lại khi bấm F5
        // hoặc khi quay lại cửa sổ.
        if place::is_virtual(folder) || volume::is_detachable(folder) {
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

    pub fn stop_watch(&mut self) {
        if let Some((_, watch, notify)) = self.watch.take() {
            if let Some(notify) = notify {
                // SAFETY: đăng ký do RegisterDeviceNotificationW trả về, hủy đúng một lần.
                let _ = unsafe { UnregisterDeviceNotification(notify) };
            }
            drop(watch);
        }
    }

    /// Đọc lại thư mục đang xem, giữ các mục đang chọn.
    pub fn refresh(&mut self) {
        if self.editing.is_some() {
            self.stale = true; // Đọc lại lúc này sẽ đóng ô đang gõ tên.
        } else {
            self.load();
        }
    }

    pub fn find_drives(&self) {
        let mail = self.mail.clone();
        let _ = thread::Builder::new()
            .name("doc-o-dia".into())
            .spawn(move || mail.send(Event::Drives(volume::drives())));
    }

    pub fn show_status(&self) {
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

    pub fn say(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.show_status();
    }

    pub fn remember(&mut self) {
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
        columns::remember(self.ui, &mut self.settings);
        self.settings.side_width = self.ui.side;
        if self.ui.preview_side > 0 {
            self.settings.preview_width = self.ui.preview_side;
        }
        self.settings.tabs = self.tabs.iter().map(|tab| tab.path().to_owned()).collect();
        self.settings.active = self.active;
    }

    pub fn save(&mut self) {
        self.remember();
        if own::write_settings(&self.settings.text()).is_err() {
            self.message = "Không lưu được cài đặt.".into();
        }
    }
}
