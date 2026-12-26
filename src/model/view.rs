//! Danh sách được xem thế nào: lọc theo chữ và điều kiện, sắp xếp, chia nhóm.

use std::cmp::Ordering;

use super::{
    entry::{Column, Entry, Sort},
    text::{fold, matches, natural},
};

/// Các mốc giờ để nói "hôm nay", "tuần trước". Cùng đơn vị với ngày của file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Days {
    pub today: u64,
    pub yesterday: u64,
    /// Thứ hai tuần này và thứ hai tuần trước.
    pub week: u64,
    pub last_week: u64,
    pub month: u64,
    pub last_month: u64,
    pub year: u64,
    pub last_year: u64,
}

pub const DAY: u64 = 24 * 60 * 60 * 10_000_000;

macro_rules! choices {
    ($(#[$note:meta])* $name:ident { $($item:ident = $label:literal),* $(,)? }) => {
        $(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($item),* }
        impl $name {
            pub const ALL: &[Self] = &[$(Self::$item),*];
            pub fn label(self) -> &'static str {
                match self { $(Self::$item => $label),* }
            }
        }
    };
}

choices! {
    /// Điều kiện về ngày sửa.
    When {
        Today = "Hôm nay",
        Week = "7 ngày qua",
        Month = "30 ngày qua",
        Year = "Năm nay",
        LastYear = "Năm trước",
        Older = "Cũ hơn nữa",
    }
}
choices! {
    /// Điều kiện về cỡ file.
    Big {
        Small = "Dưới 1 MB",
        Medium = "Từ 1 tới 100 MB",
        Large = "Từ 100 MB tới 1 GB",
        Huge = "Trên 1 GB",
    }
}
choices! {
    /// Điều kiện về loại.
    Type {
        Folder = "Thư mục",
        Picture = "Ảnh",
        Video = "Video",
        Music = "Nhạc",
        Document = "Tài liệu",
        Archive = "File nén",
    }
}

const PICTURES: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "gif", "bmp", "webp", "heic", "heif", "avif", "tif", "tiff",
    "ico", "svg", "raw", "cr2", "cr3", "nef", "arw", "dng", "psd",
];
const VIDEOS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "mpg", "mpeg", "flv", "3gp", "ts", "mts",
    "m2ts", "vob",
];
const MUSIC: &[&str] = &[
    "mp3", "wav", "flac", "m4a", "aac", "ogg", "wma", "opus", "aiff", "mid",
];
const DOCUMENTS: &[&str] = &[
    "pdf", "doc", "docx", "docm", "xls", "xlsx", "xlsm", "ppt", "pptx", "pptm", "odt", "ods",
    "odp", "rtf", "txt", "md", "csv", "epub",
];
const ARCHIVES: &[&str] = &["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso", "cab"];

impl Type {
    pub fn fits(self, entry: &Entry) -> bool {
        let list = match self {
            Self::Folder => return entry.is_dir(),
            Self::Picture => PICTURES,
            Self::Video => VIDEOS,
            Self::Music => MUSIC,
            Self::Document => DOCUMENTS,
            Self::Archive => ARCHIVES,
        };
        !entry.is_dir() && list.contains(&&*entry.extension())
    }
}

impl When {
    fn fits(self, time: u64, days: &Days) -> bool {
        let from = |start: u64| time >= start;
        match self {
            Self::Today => from(days.today),
            Self::Week => from(days.today.saturating_sub(6 * DAY)),
            Self::Month => from(days.today.saturating_sub(29 * DAY)),
            Self::Year => from(days.year),
            Self::LastYear => from(days.last_year) && time < days.year,
            Self::Older => time < days.last_year,
        }
    }
}

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

impl Big {
    fn of(size: u64) -> Self {
        match size {
            ..MB => Self::Small,
            MB..104_857_600 => Self::Medium,
            104_857_600..GB => Self::Large,
            _ => Self::Huge,
        }
    }
}

/// Điều kiện tìm ngoài chữ trong tên. Mọi điều kiện phải cùng đúng.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Find {
    /// Tìm chữ cả trong nội dung file.
    pub content: bool,
    pub when: Option<When>,
    pub big: Option<Big>,
    pub kind: Option<Type>,
}

impl Find {
    /// Có điều kiện nào tự nó đã đủ để tìm, không cần gõ chữ.
    pub fn is_narrow(&self) -> bool {
        self.when.is_some() || self.big.is_some() || self.kind.is_some()
    }
    pub fn fits(&self, entry: &Entry, days: &Days) -> bool {
        self.when.is_none_or(|when| when.fits(entry.modified, days))
            && self
                .big
                .is_none_or(|big| !entry.is_dir() && Big::of(entry.size) == big)
            && self.kind.is_none_or(|kind| kind.fits(entry))
    }
    /// Các điều kiện đang bật, để hiện cho người dùng.
    pub fn describe(&self) -> String {
        let parts = [
            self.content.then_some("cả nội dung file"),
            self.kind.map(Type::label),
            self.when.map(When::label),
            self.big.map(Big::label),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub filter: String,
    pub find: Find,
    pub show_hidden: bool,
    pub sort: Sort,
    pub group: Option<Column>,
    pub days: Days,
    /// This PC và Thùng rác: chỉ lọc tại chỗ.
    pub is_flat: bool,
}

/// Số chữ ít nhất để tìm: một chữ thì ra quá nhiều.
const SHORTEST: usize = 2;

impl View {
    /// Có đủ chữ để tìm không.
    pub fn has_words(&self) -> bool {
        self.filter.trim().chars().count() >= SHORTEST
    }
    /// Có tìm trong thư mục con không.
    pub fn is_deep(&self) -> bool {
        !self.is_flat && (self.has_words() || self.find.is_narrow())
    }
}

/// Dòng tiêu đề của nhóm: bit cao nhất bật, phần còn lại là số thứ tự trong danh sách tiêu đề.
pub const HEADING: u32 = 1 << 31;

/// Các dòng cần hiện, đã lọc, sắp xếp và chia nhóm. Trong mỗi nhóm thư mục đứng trước.
pub fn arrange(entries: &[Entry], view: &View) -> (Vec<u32>, Vec<String>) {
    let query = fold(&view.filter);
    let mut rows: Vec<u32> = (0..entries.len() as u32)
        .filter(|row| {
            let entry = &entries[*row as usize];
            entry.is_shown(view.show_hidden)
                && (matches(&entry.key, &query) || (view.find.content && entry.has_text))
                && view.find.fits(entry, &view.days)
        })
        .collect();
    let Some(column) = view.group else {
        rows.sort_by(|a, b| compare(&entries[*a as usize], &entries[*b as usize], view.sort));
        return (rows, Vec::new());
    };
    let mut grouped: Vec<((u8, String), u32)> = rows
        .into_iter()
        .map(|row| (group_of(&entries[row as usize], column, &view.days), row))
        .collect();
    let turn = view.sort.column == column && view.sort.descending;
    grouped.sort_by(|(one, a), (two, b)| {
        // Nhóm "không có" luôn ở cuối.
        let order = match (one.0 == LAST, two.0 == LAST) {
            (false, false) if turn => order_of(two, one),
            _ => order_of(one, two),
        };
        order.then_with(|| compare(&entries[*a as usize], &entries[*b as usize], view.sort))
    });
    let (mut out, mut headings) = (Vec::with_capacity(grouped.len()), Vec::new());
    for ((_, label), row) in grouped {
        if headings.last() != Some(&label) {
            out.push(HEADING | headings.len() as u32);
            headings.push(label);
        }
        out.push(row);
    }
    (out, headings)
}

fn order_of(a: &(u8, String), b: &(u8, String)) -> Ordering {
    a.0.cmp(&b.0)
        .then_with(|| natural(&fold(&a.1), &fold(&b.1)))
        .then_with(|| a.1.cmp(&b.1))
}

fn compare(a: &Entry, b: &Entry, sort: Sort) -> Ordering {
    let by_name = |a: &Entry, b: &Entry| natural(&a.key, &b.key).then_with(|| a.name.cmp(&b.name));
    let more = |entry: &Entry| entry.more.clone().unwrap_or_default();
    let order = match sort.column {
        Column::Name => by_name(a, b),
        Column::Modified => a.modified.cmp(&b.modified),
        Column::Created => a.created.cmp(&b.created),
        Column::Kind => a.extension().cmp(&b.extension()),
        Column::Size => a.size.cmp(&b.size),
        Column::Place => natural(&fold(&a.place()), &fold(&b.place())),
        Column::Author => natural(&fold(&more(a).author), &fold(&more(b).author)),
        Column::Pixels => more(a).area().cmp(&more(b).area()),
        Column::Length => more(a).length.cmp(&more(b).length),
        Column::Free => more(a).free.cmp(&more(b).free),
    };
    let order = if sort.descending {
        order.reverse()
    } else {
        order
    };
    // Bằng nhau thì theo tên từ A tới Z, dù đang sắp giảm dần.
    let order = order.then_with(|| by_name(a, b));
    b.is_dir().cmp(&a.is_dir()).then(order)
}

const LAST: u8 = u8::MAX;

/// Nhóm của một mục: thứ tự của nhóm và tên nhóm.
fn group_of(entry: &Entry, column: Column, days: &Days) -> (u8, String) {
    let folder = || (0, "Thư mục".to_owned());
    let (order, label) = match column {
        Column::Modified => day_group(entry.modified, days),
        Column::Created => day_group(entry.created, days),
        Column::Size if entry.is_dir() => return folder(),
        Column::Size => {
            let size = Big::of(entry.size);
            (1 + size as u8, size.label())
        }
        Column::Kind if entry.is_dir() => return folder(),
        Column::Kind => return (1, entry.kind()),
        Column::Author | Column::Length | Column::Pixels if entry.is_dir() => return folder(),
        Column::Author => {
            let author = entry.more.as_ref().map(|more| more.author.clone());
            match author.filter(|author| !author.is_empty()) {
                Some(author) => return (1, author),
                None => (LAST, "Không có tác giả"),
            }
        }
        _ => {
            let first = entry.key.trim_start().chars().next().unwrap_or(' ');
            return match first {
                '0'..='9' => (0, "0 – 9".into()),
                _ if first.is_alphabetic() => (1, first.to_uppercase().collect()),
                _ => (LAST, "Ký tự khác".into()),
            };
        }
    };
    (order, label.to_owned())
}

/// Ngày mới có số lớn hơn, để sắp theo ngày giảm dần thì "Hôm nay" lên đầu.
fn day_group(time: u64, days: &Days) -> (u8, &'static str) {
    match time {
        0 => (LAST, "Không rõ ngày"),
        _ if time >= days.today => (9, "Hôm nay"),
        _ if time >= days.yesterday => (8, "Hôm qua"),
        _ if time >= days.week => (7, "Đầu tuần này"),
        _ if time >= days.last_week => (6, "Tuần trước"),
        _ if time >= days.month => (5, "Đầu tháng này"),
        _ if time >= days.last_month => (4, "Tháng trước"),
        _ if time >= days.year => (3, "Đầu năm nay"),
        _ if time >= days.last_year => (2, "Năm trước"),
        _ => (1, "Lâu hơn nữa"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::entry::{DIRECTORY, HIDDEN, More, SYSTEM};
    use std::{ffi::OsStr, sync::Arc};

    fn entry(name: &str, attributes: u32, size: u64) -> Entry {
        Entry::new(name.into(), attributes, size, 0, 100 - size.min(99))
    }

    fn shown(entries: &[Entry], view: &View) -> Vec<String> {
        let (rows, headings) = arrange(entries, view);
        rows.iter()
            .map(|row| match row & HEADING {
                0 => entries[*row as usize].name.to_string_lossy().into_owned(),
                _ => format!("[{}]", headings[(row & !HEADING) as usize]),
            })
            .collect()
    }

    fn view(filter: &str) -> View {
        View {
            filter: filter.into(),
            ..View::default()
        }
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
        let normal = ["Ảnh", "b2.txt", "b10.txt", "he-thong-khong-an"];
        assert_eq!(shown(&list, &view("")), normal);
        assert_eq!(shown(&list, &view("anh")), ["Ảnh"]);
        let all = View {
            show_hidden: true,
            ..View::default()
        };
        let names = ["Ảnh", "an.sys", "b2.txt", "b10.txt", "he-thong-khong-an"];
        assert_eq!(shown(&list, &all), names);
        let size = View {
            sort: Sort {
                column: Column::Size,
                descending: true,
            },
            ..View::default()
        };
        assert_eq!(shown(&list, &size)[..3], ["Ảnh", "b2.txt", "b10.txt"]);
    }

    #[test]
    fn ket_qua_trong_thu_muc_con() {
        // Chỉ so tên, không so tên thư mục chứa nó.
        let mut list = [entry("Hóa đơn.PDF", 0, 1).within(OsStr::new(r"v1.2\Tháng 1"))];
        assert_eq!(shown(&list, &view("hoa")).len(), 1);
        assert_eq!(shown(&list, &view("thang")).len(), 0);
        // Có chữ trong nội dung thì hiện, khi đang bật tìm trong nội dung.
        list[0].has_text = true;
        let mut inside = view("thang");
        assert_eq!(shown(&list, &inside).len(), 0);
        inside.find.content = true;
        assert_eq!(shown(&list, &inside).len(), 1);
    }

    fn days() -> Days {
        Days {
            today: 1000 * DAY,
            yesterday: 999 * DAY,
            week: 998 * DAY,
            last_week: 991 * DAY,
            month: 985 * DAY,
            last_month: 955 * DAY,
            year: 800 * DAY,
            last_year: 435 * DAY,
        }
    }

    fn dated(name: &str, day: u64) -> Entry {
        Entry::new(name.into(), 0, 5, 0, day * DAY + 1)
    }

    #[test]
    fn dieu_kien() {
        let list = [
            dated("nay.jpg", 1000),
            dated("tuan.docx", 994),
            dated("nam.jpg", 810),
            dated("cu.mp4", 100),
        ];
        let find = |find: Find| {
            shown(
                &list,
                &View {
                    find,
                    days: days(),
                    ..View::default()
                },
            )
        };
        let when = |when| {
            find(Find {
                when: Some(when),
                ..Find::default()
            })
        };
        assert_eq!(when(When::Today), ["nay.jpg"]);
        assert_eq!(when(When::Week), ["nay.jpg", "tuan.docx"]);
        assert_eq!(when(When::Year).len(), 3);
        assert_eq!(when(When::LastYear).len(), 0);
        assert_eq!(when(When::Older), ["cu.mp4"]);
        let both = Find {
            when: Some(When::Year),
            kind: Some(Type::Picture),
            ..Find::default()
        };
        assert_eq!(find(both), ["nam.jpg", "nay.jpg"]);
        assert_eq!(both.describe(), "Ảnh, Năm nay");
        assert!(Big::of(MB) == Big::Medium && Big::of(MB - 1) == Big::Small);
        assert!(Big::of(100 * MB) == Big::Large && Big::of(GB) == Big::Huge);
    }

    #[test]
    fn khi_nao_tim_sau() {
        assert!(!view("a").is_deep() && view("ab").is_deep());
        let mut narrow = view("");
        narrow.find.big = Some(Big::Huge);
        assert!(narrow.is_deep());
        narrow.is_flat = true;
        assert!(!narrow.is_deep());
        let mut content = view("");
        content.find.content = true;
        assert!(!content.is_deep(), "chưa gõ chữ thì chưa có gì để tìm");
    }

    #[test]
    fn chia_nhom() {
        let list = [
            dated("cu.txt", 100),
            dated("b.txt", 1000),
            dated("a.txt", 1000),
        ];
        let mut by_day = View {
            group: Some(Column::Modified),
            days: days(),
            ..View::default()
        };
        by_day.sort.column = Column::Modified;
        by_day.sort.descending = true;
        assert_eq!(
            shown(&list, &by_day),
            ["[Hôm nay]", "a.txt", "b.txt", "[Lâu hơn nữa]", "cu.txt"]
        );
        by_day.sort.descending = false;
        assert_eq!(shown(&list, &by_day)[0], "[Lâu hơn nữa]");
        let names = [
            entry("Ảnh", DIRECTORY, 0),
            entry("áo.txt", 0, 1),
            entry("9.txt", 0, 1),
            entry("_x", 0, 1),
        ];
        let by_name = View {
            group: Some(Column::Name),
            ..View::default()
        };
        assert_eq!(
            shown(&names, &by_name),
            [
                "[0 – 9]",
                "9.txt",
                "[A]",
                "Ảnh",
                "áo.txt",
                "[Ký tự khác]",
                "_x"
            ]
        );
    }

    #[test]
    fn nhom_khong_tac_gia_o_cuoi() {
        let mut list = [entry("a", 0, 1), entry("b", 0, 1), entry("c", 0, 1)];
        for (index, author) in [(1, "An"), (2, "Bình")] {
            list[index].more = Some(Arc::new(More {
                author: author.into(),
                ..More::default()
            }));
        }
        let mut view = View {
            group: Some(Column::Author),
            ..View::default()
        };
        view.sort.column = Column::Author;
        let up = ["[An]", "b", "[Bình]", "c", "[Không có tác giả]", "a"];
        assert_eq!(shown(&list, &view), up);
        view.sort.descending = true;
        let down = ["[Bình]", "c", "[An]", "b", "[Không có tác giả]", "a"];
        assert_eq!(shown(&list, &view), down);
    }
}
