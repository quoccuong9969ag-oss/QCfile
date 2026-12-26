//! Một dòng trong danh sách và các cột của nó.

use std::{
    ffi::{OsStr, OsString},
    sync::Arc,
};

use super::text::fold;

pub const HIDDEN: u32 = 0x2;
pub const SYSTEM: u32 = 0x4;
pub const DIRECTORY: u32 = 0x10;
pub const REPARSE: u32 = 0x400;
const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x4_0000;
const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

/// Những điều chỉ vài mục có: ổ đĩa, mục trong Thùng rác, hoặc file đã đọc thêm chi tiết.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct More {
    /// Tên để hiện, khi `Entry::name` là đường dẫn đầy đủ.
    pub title: Option<String>,
    /// Thư mục cũ của mục trong Thùng rác.
    pub place: String,
    pub icon: Option<i32>,
    /// Chỗ trống của ổ đĩa.
    pub free: Option<u64>,
    pub author: String,
    /// Ngang và dọc của ảnh, video.
    pub pixels: (u32, u32),
    /// Độ dài của nhạc, video, tính bằng giây.
    pub length: u64,
}

impl More {
    pub fn area(&self) -> u64 {
        u64::from(self.pixels.0) * u64::from(self.pixels.1)
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// Tên gốc, giữ nguyên cả ký tự lạ để thao tác không trúng nhầm file. Kết quả tìm trong thư mục
    /// con thì kèm đường đi từ thư mục đang xem: `2026\Tháng 1\a.pdf`.
    pub name: OsString,
    /// Tên đã bỏ dấu, để lọc và sắp xếp.
    pub key: String,
    pub attributes: u32,
    pub size: u64,
    pub created: u64,
    pub modified: u64,
    /// Nội dung có chữ đang tìm.
    pub has_text: bool,
    pub more: Option<Arc<More>>,
}

impl Entry {
    pub fn new(name: OsString, attributes: u32, size: u64, created: u64, modified: u64) -> Self {
        let key = fold(&name.to_string_lossy());
        Self {
            name,
            key,
            attributes,
            size,
            created,
            modified,
            has_text: false,
            more: None,
        }
    }
    /// Mục mang tên riêng để hiện; `name` là đường dẫn đầy đủ.
    pub fn titled(mut self, more: More) -> Self {
        self.key = fold(more.title.as_deref().unwrap_or_default());
        self.more = Some(Arc::new(more));
        self
    }
    /// Mục này khi nhìn từ một thư mục ở trên, cách nhau `inside`.
    pub fn within(mut self, inside: &OsStr) -> Self {
        let mut name = inside.to_owned();
        name.push("\\");
        name.push(&self.name);
        self.name = name;
        self
    }
    /// Tên để hiện, không kèm đường đi.
    pub fn title(&self) -> String {
        if let Some(title) = self.more.as_ref().and_then(|more| more.title.clone()) {
            return title;
        }
        split_place(&self.name.to_string_lossy()).1.to_owned()
    }
    /// Thư mục con chứa mục này; rỗng là nằm ngay trong thư mục đang xem.
    pub fn place(&self) -> String {
        if let Some(more) = self.more.as_ref().filter(|more| more.title.is_some()) {
            return more.place.clone();
        }
        split_place(&self.name.to_string_lossy()).0.to_owned()
    }
    pub fn is_shown(&self, show_hidden: bool) -> bool {
        !self.is_protected() && (show_hidden || !self.is_hidden())
    }
    pub fn is_dir(&self) -> bool {
        self.attributes & DIRECTORY != 0
    }
    pub fn is_hidden(&self) -> bool {
        self.attributes & HIDDEN != 0
    }
    /// Vừa ẩn vừa thuộc hệ thống (`pagefile.sys`, `$Recycle.Bin`): Explorer không hiện các mục này kể
    /// cả khi bật hiện file ẩn, và xóa nhầm thì nguy hiểm.
    pub fn is_protected(&self) -> bool {
        self.attributes & (HIDDEN | SYSTEM) == HIDDEN | SYSTEM
    }
    /// Nội dung còn trên đám mây: mở ra là Windows tải về.
    pub fn is_cloud(&self) -> bool {
        self.attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
    }
    /// Junction hoặc symlink. File đám mây cũng mang cờ này nhưng không dẫn đi nơi khác.
    pub fn is_link(&self) -> bool {
        self.attributes & REPARSE != 0 && !self.is_cloud()
    }
    pub fn extension(&self) -> String {
        extension(&self.name)
    }
    pub fn kind(&self) -> String {
        if self.more.as_ref().is_some_and(|more| more.free.is_some()) {
            return "Ổ đĩa".to_owned();
        }
        if self.is_dir() {
            return if self.is_link() {
                "Liên kết"
            } else {
                "Thư mục"
            }
            .to_owned();
        }
        match self.extension() {
            ext if ext.is_empty() => "File".to_owned(),
            ext => ext.to_uppercase(),
        }
    }
}

fn split_place(name: &str) -> (&str, &str) {
    name.rsplit_once('\\').unwrap_or(("", name))
}

/// Đuôi file viết thường, không có dấu chấm.
pub fn extension(name: &OsStr) -> String {
    let name = name.to_string_lossy();
    let name = split_place(&name).1;
    match name.rfind('.') {
        Some(at) if at > 0 => name[at + 1..].to_lowercase(),
        _ => String::new(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Column {
    #[default]
    Name,
    Modified,
    Kind,
    Size,
    /// Thư mục chứa mục này, khi đang tìm; chỗ cũ, khi xem Thùng rác.
    Place,
    Created,
    Author,
    Pixels,
    Length,
    /// Chỗ trống của ổ đĩa.
    Free,
}

impl Column {
    pub const COUNT: usize = 10;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Name,
        Self::Modified,
        Self::Kind,
        Self::Size,
        Self::Place,
        Self::Created,
        Self::Author,
        Self::Pixels,
        Self::Length,
        Self::Free,
    ];
    /// Các cột người dùng bật tắt được, theo thứ tự hiện.
    pub const CHOICES: [Self; 7] = [
        Self::Modified,
        Self::Kind,
        Self::Size,
        Self::Created,
        Self::Author,
        Self::Pixels,
        Self::Length,
    ];
    /// Các cột chia nhóm được.
    pub const GROUPS: [Self; 6] = [
        Self::Name,
        Self::Modified,
        Self::Created,
        Self::Kind,
        Self::Size,
        Self::Author,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Tên",
            Self::Modified => "Ngày sửa",
            Self::Kind => "Loại",
            Self::Size => "Cỡ",
            Self::Place => "Nằm trong",
            Self::Created => "Ngày tạo",
            Self::Author => "Tác giả",
            Self::Pixels => "Kích thước ảnh",
            Self::Length => "Độ dài",
            Self::Free => "Còn trống",
        }
    }
    /// Phải mở từng file mới biết.
    pub fn needs_reading(self) -> bool {
        matches!(self, Self::Author | Self::Pixels | Self::Length)
    }
    /// Số thì canh phải.
    pub fn is_number(self) -> bool {
        matches!(self, Self::Size | Self::Free | Self::Length)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, attributes: u32, size: u64) -> Entry {
        Entry::new(name.into(), attributes, size, 0, 100 - size)
    }

    #[test]
    fn ket_qua_trong_thu_muc_con() {
        let found = entry("Hóa đơn.PDF", 0, 1).within(OsStr::new(r"v1.2\Tháng 1"));
        assert_eq!(found.name, OsStr::new(r"v1.2\Tháng 1\Hóa đơn.PDF"));
        assert_eq!(
            (found.title(), found.place()),
            ("Hóa đơn.PDF".into(), r"v1.2\Tháng 1".into())
        );
        assert_eq!(found.extension(), "pdf");
        assert_eq!(entry("doc", 0, 1).within(OsStr::new("v1.2")).kind(), "File");
    }

    #[test]
    fn muc_co_ten_rieng() {
        let path = r"C:\$Recycle.Bin\S-1\$RAB.txt";
        let binned = entry(path, 0, 1).titled(More {
            title: Some("Hóa đơn.txt".into()),
            place: r"D:\Kho".into(),
            ..More::default()
        });
        assert_eq!(
            (binned.title(), binned.place()),
            ("Hóa đơn.txt".into(), r"D:\Kho".into())
        );
        assert_eq!((&*binned.key, &*binned.kind()), ("hoa don.txt", "TXT"));
        let drive = entry(r"C:\", DIRECTORY, 9).titled(More {
            title: Some("Windows (C:)".into()),
            free: Some(3),
            ..More::default()
        });
        assert_eq!((&*drive.title(), &*drive.kind()), ("Windows (C:)", "Ổ đĩa"));
    }

    #[test]
    fn duoi_file() {
        assert_eq!(entry("hoadon.pdf.exe", 0, 0).kind(), "EXE");
        assert_eq!(entry(".gitignore", 0, 0).kind(), "File");
        assert_eq!(entry("a.b", DIRECTORY, 0).kind(), "Thư mục");
    }

    #[test]
    fn file_dam_may_khong_phai_lien_ket() {
        assert!(entry("a", REPARSE | DIRECTORY, 0).is_link());
        assert!(!entry("a", REPARSE | RECALL_ON_DATA_ACCESS, 0).is_link());
    }
}
