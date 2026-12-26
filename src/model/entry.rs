//! Một dòng trong danh sách, cách sắp xếp và lọc.

use std::ffi::{OsStr, OsString};

use super::text::{fold, matches, natural};

pub const HIDDEN: u32 = 0x2;
pub const SYSTEM: u32 = 0x4;
pub const DIRECTORY: u32 = 0x10;
pub const REPARSE: u32 = 0x400;
const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x4_0000;
const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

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
        }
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
        split_place(&self.name.to_string_lossy()).1.to_owned()
    }
    /// Thư mục con chứa mục này; rỗng là nằm ngay trong thư mục đang xem.
    pub fn place(&self) -> String {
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
}

impl Column {
    pub const ALL: [Self; 4] = [Self::Name, Self::Modified, Self::Kind, Self::Size];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}

/// Số thứ tự các dòng cần hiện, đã lọc và sắp xếp. Thư mục luôn đứng trước.
pub fn arrange(entries: &[Entry], filter: &str, show_hidden: bool, sort: Sort) -> Vec<u32> {
    let query = fold(filter);
    let mut rows: Vec<u32> = (0..entries.len() as u32)
        .filter(|row| {
            let entry = &entries[*row as usize];
            entry.is_shown(show_hidden) && matches(&entry.key, &query)
        })
        .collect();
    let by_name = |a: &Entry, b: &Entry| natural(&a.key, &b.key).then_with(|| a.name.cmp(&b.name));
    rows.sort_by(|a, b| {
        let (a, b) = (&entries[*a as usize], &entries[*b as usize]);
        let order = match sort.column {
            Column::Name => by_name(a, b),
            Column::Modified => a.modified.cmp(&b.modified),
            Column::Kind => a.extension().cmp(&b.extension()),
            Column::Size => a.size.cmp(&b.size),
        };
        let order = if sort.descending {
            order.reverse()
        } else {
            order
        };
        // Bằng nhau thì theo tên từ A tới Z, dù đang sắp giảm dần.
        let order = order.then_with(|| by_name(a, b));
        b.is_dir().cmp(&a.is_dir()).then(order)
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, attributes: u32, size: u64) -> Entry {
        Entry::new(name.into(), attributes, size, 0, 100 - size)
    }

    fn shown(entries: &[Entry], filter: &str, hidden: bool, sort: Sort) -> Vec<String> {
        arrange(entries, filter, hidden, sort)
            .iter()
            .map(|row| entries[*row as usize].name.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn thu_muc_truoc_va_an_file_an() {
        let list = [
            entry("b10.txt", 0, 1),
            entry("b2.txt", 0, 9),
            entry("Ảnh", DIRECTORY, 0),
            entry("an.sys", HIDDEN, 0),
            entry("pagefile.sys", HIDDEN | SYSTEM, 0),
            entry("he-thong-khong-an", SYSTEM, 0),
        ];
        let name = Sort::default();
        let normal = ["Ảnh", "b2.txt", "b10.txt", "he-thong-khong-an"];
        assert_eq!(shown(&list, "", false, name), normal);
        assert_eq!(shown(&list, "anh", false, name), ["Ảnh"]);
        let all = ["Ảnh", "an.sys", "b2.txt", "b10.txt", "he-thong-khong-an"];
        assert_eq!(shown(&list, "", true, name), all);
        let size = Sort {
            column: Column::Size,
            descending: true,
        };
        assert_eq!(
            shown(&list, "", false, size)[..3],
            ["Ảnh", "b2.txt", "b10.txt"]
        );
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
        // Chỉ so tên, không so tên thư mục chứa nó.
        let list = [found];
        assert_eq!(shown(&list, "hoa", false, Sort::default()).len(), 1);
        assert_eq!(shown(&list, "thang", false, Sort::default()).len(), 0);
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
