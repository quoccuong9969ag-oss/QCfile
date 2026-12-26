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
    /// Xem dạng lưới, có hình thu nhỏ.
    Grid,
    BigGrid,
}

impl IconSize {
    pub const ALL: [Self; 5] = [
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::Grid,
        Self::BigGrid,
    ];
    const NAMES: [&str; 5] = ["nho", "vua", "lon", "luoi", "luoi-lon"];

    /// Cạnh của hình trong dạng lưới, tính theo màn hình 96 dpi. `None` là xem dạng danh sách.
    pub fn tile(self) -> Option<i32> {
        match self {
            Self::Grid => Some(96),
            Self::BigGrid => Some(176),
            _ => None,
        }
    }

    pub fn step(self, bigger: bool) -> Self {
        let at = self as usize;
        Self::ALL[if bigger {
            (at + 1).min(Self::ALL.len() - 1)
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
    /// Độ rộng của từng cột, theo thứ tự của `Column::ALL`.
    pub widths: [i32; Column::COUNT],
    pub shown: [bool; Column::COUNT],
    pub group: Option<Column>,
    /// Khung xem trước, và độ rộng của nó và của cột trái.
    pub preview: bool,
    pub preview_width: i32,
    pub side_width: i32,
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
            widths: [360, 130, 90, 90, 260, 130, 160, 120, 80, 100],
            shown: std::array::from_fn(|at| at < 4),
            group: None,
            preview: false,
            preview_width: 340,
            side_width: 210,
            icons: IconSize::Small,
            shell_menu: true,
        }
    }
}

const COLUMNS: [&str; Column::COUNT] = [
    "ten",
    "ngay",
    "loai",
    "co",
    "cho",
    "tao",
    "tac-gia",
    "ngang-doc",
    "do-dai",
    "trong",
];

fn column(name: &str) -> Option<Column> {
    let at = COLUMNS.iter().position(|known| *known == name)?;
    Some(Column::ALL[at])
}

const WIDTHS: std::ops::RangeInclusive<i32> = 30..=3000;
pub const SIDE_WIDTHS: std::ops::RangeInclusive<i32> = 120..=1200;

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
                    if let Some(column) = column(value) {
                        settings.sort.column = column;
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
                // Bốn cột đầu, như các bản trước 1.5 vẫn ghi.
                "cot" => {
                    for (old, new) in settings
                        .widths
                        .iter_mut()
                        .zip(numbers(value).iter().flatten())
                    {
                        *old = clamp(*new, WIDTHS);
                    }
                }
                "cot-hien" => {
                    settings.shown = std::array::from_fn(|at| {
                        at == 0 || value.split(' ').any(|name| name == COLUMNS[at])
                    });
                }
                "cot-rong" => {
                    for (name, width) in value.split(' ').filter_map(|part| part.split_once(':')) {
                        if let Some((column, width)) = column(name).zip(width.parse().ok()) {
                            settings.widths[column as usize] = clamp(width, WIDTHS);
                        }
                    }
                }
                "nhom-theo" => {
                    settings.group = column(value).filter(|at| Column::GROUPS.contains(at));
                }
                "xem-truoc" => settings.preview = yes,
                "xem-truoc-rong" => {
                    if let Ok(width) = value.parse() {
                        settings.preview_width = clamp(width, SIDE_WIDTHS);
                    }
                }
                "cot-trai-rong" => {
                    if let Ok(width) = value.parse() {
                        settings.side_width = clamp(width, SIDE_WIDTHS);
                    }
                }
                _ => {}
            }
        }
        settings.active = settings.active.min(settings.tabs.len().saturating_sub(1));
        settings
    }

    /// Độ rộng của khung xem trước, 0 là đang tắt.
    pub fn preview_side(&self) -> i32 {
        if self.preview { self.preview_width } else { 0 }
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
        let [name, modified, kind, size, ..] = self.widths;
        line("cot", &list([name, modified, kind, size]));
        let shown: Vec<&str> = COLUMNS
            .into_iter()
            .zip(self.shown)
            .filter_map(|(name, shown)| shown.then_some(name))
            .collect();
        line("cot-hien", &shown.join(" "));
        let widths = COLUMNS.iter().zip(self.widths).skip(4);
        let widths: Vec<String> = widths.map(|(name, w)| format!("{name}:{w}")).collect();
        line("cot-rong", &widths.join(" "));
        if let Some(group) = self.group {
            line("nhom-theo", COLUMNS[group as usize]);
        }
        line("xem-truoc", yes(self.preview));
        line("xem-truoc-rong", &self.preview_width.to_string());
        line("cot-trai-rong", &self.side_width.to_string());
        line("co-icon", IconSize::NAMES[self.icons as usize]);
        line("menu-windows", yes(self.shell_menu));
        out
    }
}

fn clamp(value: i32, range: std::ops::RangeInclusive<i32>) -> i32 {
    value.clamp(*range.start(), *range.end())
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
            widths: std::array::from_fn(|at| 100 + at as i32),
            shown: std::array::from_fn(|at| at % 2 == 0),
            group: Some(Column::Author),
            preview: true,
            preview_width: 500,
            side_width: 300,
            icons: IconSize::BigGrid,
            shell_menu: false,
        };
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn doc_file_cua_ban_cu() {
        let settings = Settings::parse("cot=400 1 90 80\r\nsap-theo=co\r\n");
        assert_eq!(settings.widths[..5], [400, 30, 90, 80, 260]);
        assert_eq!(settings.shown, Settings::default().shown);
        assert_eq!(settings.sort.column, Column::Size);
        assert_eq!(Settings::parse("nhom-theo=trong").group, None);
    }

    #[test]
    fn file_hong_van_mo_duoc() {
        let settings = Settings::parse("tab=C:\\\r\nrac\r\ntab-dang-xem=9\r\ncua-so=1 2\r\ncot=x");
        assert_eq!((settings.tabs.len(), settings.active), (1, 0));
        assert_eq!(settings.window, None);
        assert_eq!(settings.widths, Settings::default().widths);
        assert!(settings.sandbox_on, "không rõ thì bật chế độ thử");
    }
}
