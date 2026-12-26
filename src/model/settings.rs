//! Cài đặt lưu giữa các lần mở, dạng `tên=giá trị` mỗi dòng. Dòng lạ hoặc hỏng thì bỏ qua.

use std::path::PathBuf;

use super::entry::{Column, Sort};

/// Cỡ icon trong danh sách.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconSize {
    #[default]
    Small,
    Medium,
    Large,
}

impl IconSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
    const NAMES: [&str; 3] = ["nho", "vua", "lon"];

    pub fn step(self, bigger: bool) -> Self {
        let at = self as usize;
        Self::ALL[if bigger {
            (at + 1).min(2)
        } else {
            at.saturating_sub(1)
        }]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub tabs: Vec<PathBuf>,
    pub active: usize,
    pub pins: Vec<PathBuf>,
    pub sort: Sort,
    pub show_hidden: bool,
    /// Chế độ thử. Từ bản 1.0 tắt sẵn; người đang bật thì vẫn giữ nguyên.
    pub sandbox_on: bool,
    pub sandbox: PathBuf,
    /// Trái, trên, rộng, cao, tính theo màn hình 96 dpi cho rộng và cao.
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    pub columns: [i32; 4],
    pub icons: IconSize,
    /// Menu chuột phải có cả mục của Windows và phần mềm khác.
    pub shell_menu: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            pins: Vec::new(),
            sort: Sort::default(),
            show_hidden: false,
            sandbox_on: false,
            sandbox: PathBuf::new(),
            window: None,
            maximized: false,
            columns: [360, 130, 90, 90],
            icons: IconSize::Small,
            shell_menu: true,
        }
    }
}

const COLUMNS: [&str; 4] = ["ten", "ngay", "loai", "co"];

impl Settings {
    pub fn parse(text: &str) -> Self {
        // File cài đặt hỏng, mất dòng này thì coi như đang bật: thà chặn nhầm còn hơn sửa nhầm.
        let mut settings = Self {
            sandbox_on: true,
            ..Self::default()
        };
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let yes = value == "co";
            match key {
                "tab" => settings.tabs.push(value.into()),
                "ghim" => settings.pins.push(value.into()),
                "tab-dang-xem" => settings.active = value.parse().unwrap_or(0),
                "sap-theo" => {
                    if let Some(at) = COLUMNS.iter().position(|name| *name == value) {
                        settings.sort.column = Column::ALL[at];
                    }
                }
                "giam-dan" => settings.sort.descending = yes,
                "hien-file-an" => settings.show_hidden = yes,
                "che-do-thu" => settings.sandbox_on = yes,
                "thu-muc-thu" => settings.sandbox = value.into(),
                "co-icon" => {
                    if let Some(at) = IconSize::NAMES.iter().position(|name| *name == value) {
                        settings.icons = IconSize::ALL[at];
                    }
                }
                "menu-windows" => settings.shell_menu = yes,
                "phong-to" => settings.maximized = yes,
                "cua-so" => settings.window = numbers(value).filter(|w| w[2] > 0 && w[3] > 0),
                "cot" => {
                    if let Some(widths) = numbers(value) {
                        settings.columns = widths.map(|width| width.clamp(30, 3000));
                    }
                }
                _ => {}
            }
        }
        settings.active = settings.active.min(settings.tabs.len().saturating_sub(1));
        settings
    }

    pub fn text(&self) -> String {
        let yes = |value| if value { "co" } else { "khong" };
        let list = |values: [i32; 4]| values.map(|value| value.to_string()).join(" ");
        let mut out = String::new();
        let mut line = |key: &str, value: &str| {
            // Xuống dòng không có trong đường dẫn Windows, nên giá trị luôn gọn trong một dòng.
            out.push_str(&format!("{key}={value}\r\n"));
        };
        for path in self.tabs.iter().filter_map(|path| path.to_str()) {
            line("tab", path);
        }
        line("tab-dang-xem", &self.active.to_string());
        for path in self.pins.iter().filter_map(|path| path.to_str()) {
            line("ghim", path);
        }
        line("sap-theo", COLUMNS[self.sort.column as usize]);
        line("giam-dan", yes(self.sort.descending));
        line("hien-file-an", yes(self.show_hidden));
        line("che-do-thu", yes(self.sandbox_on));
        line("thu-muc-thu", self.sandbox.to_str().unwrap_or_default());
        if let Some(window) = self.window {
            line("cua-so", &list(window));
        }
        line("phong-to", yes(self.maximized));
        line("cot", &list(self.columns));
        line("co-icon", IconSize::NAMES[self.icons as usize]);
        line("menu-windows", yes(self.shell_menu));
        out
    }
}

fn numbers(text: &str) -> Option<[i32; 4]> {
    let values: Option<Vec<i32>> = text.split(' ').map(|part| part.parse().ok()).collect();
    values?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghi_roi_doc_lai() {
        let settings = Settings {
            tabs: vec![r"D:\Hóa đơn = 2026".into(), r"C:\".into()],
            active: 1,
            pins: vec![r"D:\Kho".into()],
            sort: Sort {
                column: Column::Size,
                descending: true,
            },
            show_hidden: true,
            sandbox_on: false,
            sandbox: r"D:\Thu".into(),
            window: Some([-5, 0, 900, 600]),
            maximized: true,
            columns: [100, 200, 300, 400],
            icons: IconSize::Large,
            shell_menu: false,
        };
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn file_hong_van_mo_duoc() {
        let settings = Settings::parse("tab=C:\\\r\nrac\r\ntab-dang-xem=9\r\ncua-so=1 2\r\ncot=x");
        assert_eq!((settings.tabs.len(), settings.active), (1, 0));
        assert_eq!(settings.window, None);
        assert_eq!(settings.columns, Settings::default().columns);
        assert!(settings.sandbox_on, "không rõ thì bật chế độ thử");
    }
}
