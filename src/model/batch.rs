//! Đổi tên nhiều mục cùng lúc: tính tên mới và xét trước xem đổi được không.

use std::collections::{HashMap, HashSet};

use super::{
    names::{problem, split},
    text::fold,
};

/// Cách đổi. Đuôi file luôn được giữ nguyên.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Replace,
    Number,
    Before,
    After,
    Lower,
    Upper,
    NoMarks,
}

impl Way {
    pub const ALL: [Self; 7] = [
        Self::Replace,
        Self::Number,
        Self::Before,
        Self::After,
        Self::Lower,
        Self::Upper,
        Self::NoMarks,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Replace => "Thay chữ trong tên",
            Self::Number => "Đặt tên mới kèm số thứ tự",
            Self::Before => "Thêm chữ vào đầu tên",
            Self::After => "Thêm chữ vào cuối tên",
            Self::Lower => "Đổi thành chữ thường",
            Self::Upper => "Đổi thành CHỮ HOA",
            Self::NoMarks => "Bỏ dấu tiếng Việt",
        }
    }
    /// Tên của hai ô gõ; ô không dùng thì không có tên.
    pub fn inputs(self) -> [Option<&'static str>; 2] {
        match self {
            Self::Replace => [Some("Tìm chữ:"), Some("Thay bằng:")],
            Self::Number => [Some("Tên mới:"), Some("Số bắt đầu:")],
            Self::Before | Self::After => [Some("Chữ cần thêm:"), None],
            Self::Lower | Self::Upper | Self::NoMarks => [None, None],
        }
    }
}

/// Tên mới của một mục. `index` là thứ tự trong danh sách, `count` là tổng số mục.
fn renamed(
    name: &str,
    is_dir: bool,
    way: Way,
    [a, b]: [&str; 2],
    index: usize,
    count: usize,
) -> String {
    let (stem, extension) = split(name, is_dir);
    let stem = match way {
        Way::Replace => replace(stem, a, b),
        Way::Number if a.trim().is_empty() => stem.to_owned(),
        Way::Number => {
            let start: usize = b.trim().parse().unwrap_or(1);
            // Đủ số 0 ở trước để app nào sắp theo tên cũng ra đúng thứ tự.
            let width = b
                .trim()
                .len()
                .max((start + count.max(1) - 1).to_string().len());
            format!("{} {:0width$}", a.trim(), start + index)
        }
        Way::Before => format!("{a}{stem}"),
        Way::After => format!("{stem}{b}", b = a),
        Way::Lower => stem.to_lowercase(),
        Way::Upper => stem.to_uppercase(),
        Way::NoMarks => without_marks(stem),
    };
    stem + extension
}

/// Thay mọi chỗ có `from`, không phân biệt hoa thường.
fn replace(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_owned();
    }
    let lower = |letter: char| letter.to_lowercase().collect::<String>();
    let wanted: Vec<String> = from.chars().map(lower).collect();
    let letters: Vec<char> = text.chars().collect();
    let (mut out, mut at) = (String::new(), 0);
    while at < letters.len() {
        let here = letters.get(at..at + wanted.len());
        if here.is_some_and(|here| here.iter().zip(&wanted).all(|(x, y)| lower(*x) == *y)) {
            out.push_str(to);
            at += wanted.len();
        } else {
            out.push(letters[at]);
            at += 1;
        }
    }
    out
}

/// Bỏ dấu mà giữ chữ hoa.
fn without_marks(text: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    text.nfd()
        .filter(|letter| !is_combining_mark(*letter))
        .map(|letter| match letter {
            'đ' => 'd',
            'Đ' => 'D',
            other => other,
        })
        .collect()
}

/// Một dòng trong bảng xem trước.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub name: String,
    /// Lý do không đổi được.
    pub problem: Option<String>,
}

/// Tên mới của mọi mục. `items` là tên và có phải thư mục không; `others` là tên các mục khác đang
/// nằm cùng thư mục, không được trùng.
pub fn plan(
    items: &[(String, bool)],
    others: &HashSet<String>,
    way: Way,
    inputs: [&str; 2],
) -> Vec<Change> {
    let names: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(index, (name, is_dir))| renamed(name, *is_dir, way, inputs, index, items.len()))
        .collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for name in &names {
        *seen.entry(name.to_lowercase()).or_default() += 1;
    }
    names
        .into_iter()
        .zip(items)
        .map(|(name, (old, _))| {
            let key = name.to_lowercase();
            let problem = if name == *old {
                None
            } else if let Some(reason) = problem(&name) {
                Some(reason.to_owned())
            } else if seen[&key] > 1 {
                Some("Trùng tên với mục khác trong bảng này.".to_owned())
            } else if others.contains(&key) {
                Some("Đã có mục tên này trong thư mục.".to_owned())
            } else {
                None
            };
            Change { name, problem }
        })
        .collect()
}

/// Phần tên giống nhau ở đầu mọi mục, làm gợi ý cho tên mới.
pub fn common_start(items: &[(String, bool)]) -> String {
    let stem = |item: &(String, bool)| split(&item.0, item.1).0.to_owned();
    let mut common = items.first().map(stem).unwrap_or_default();
    for item in &items[1.min(items.len())..] {
        let other = stem(item);
        let same = common
            .chars()
            .zip(other.chars())
            .take_while(|(a, b)| fold(&a.to_string()) == fold(&b.to_string()))
            .count();
        common = common.chars().take(same).collect();
    }
    common
        .trim_end_matches(|c: char| !c.is_alphabetic())
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(items: &[&str], way: Way, inputs: [&str; 2]) -> Vec<String> {
        let items: Vec<_> = items.iter().map(|name| (name.to_string(), false)).collect();
        plan(&items, &HashSet::new(), way, inputs)
            .into_iter()
            .map(|change| change.name)
            .collect()
    }

    #[test]
    fn cac_cach_doi() {
        assert_eq!(
            names(&["IMG_1.jpg", "img 2.JPG"], Way::Replace, ["img", "Ảnh"]),
            ["Ảnh_1.jpg", "Ảnh 2.JPG"]
        );
        // Chữ ở đuôi file không bị thay.
        assert_eq!(names(&["pdf.pdf"], Way::Replace, ["pdf", "x"]), ["x.pdf"]);
        assert_eq!(names(&["a.txt"], Way::Replace, ["", "x"]), ["a.txt"]);
        assert_eq!(
            names(&["Đơn Ế.txt"], Way::Replace, ["ế", "e"]),
            ["Đơn e.txt"]
        );
        assert_eq!(
            names(&["b.png", "a.gif"], Way::Number, ["Biển", "9"]),
            ["Biển 09.png", "Biển 10.gif"]
        );
        assert_eq!(names(&["b"], Way::Number, ["Biển", "001"]), ["Biển 001"]);
        assert_eq!(names(&["b.c"], Way::Before, ["2026 ", ""]), ["2026 b.c"]);
        assert_eq!(names(&["b.c"], Way::After, [" cũ", ""]), ["b cũ.c"]);
        assert_eq!(
            names(&["Ảnh Đẹp.JPG"], Way::NoMarks, ["", ""]),
            ["Anh Dep.JPG"]
        );
        assert_eq!(names(&["Ảnh.JPG"], Way::Lower, ["", ""]), ["ảnh.JPG"]);
        assert_eq!(names(&["ảnh.jpg"], Way::Upper, ["", ""]), ["ẢNH.jpg"]);
    }

    #[test]
    fn thu_muc_khong_co_duoi() {
        let items = [("v1.2".to_owned(), true)];
        let made = plan(&items, &HashSet::new(), Way::After, [" cũ", ""]);
        assert_eq!(made[0].name, "v1.2 cũ");
    }

    #[test]
    fn bao_truoc_cho_khong_doi_duoc() {
        let items = [("a1.txt".to_owned(), false), ("a2.txt".to_owned(), false)];
        let others = HashSet::from(["có.txt".to_owned()]);
        let problems = |way, inputs| {
            plan(&items, &others, way, inputs)
                .into_iter()
                .filter(|change| change.problem.is_some())
                .count()
        };
        assert_eq!(problems(Way::Replace, ["a", "b"]), 0);
        assert_eq!(problems(Way::Replace, ["a1", "Có"]), 1);
        assert_eq!(problems(Way::Replace, ["a", "a:"]), 2);
        // Tên mới của mục này là tên cũ của mục kia: hai mục cùng tên a2.
        assert_eq!(problems(Way::Replace, ["1", "2"]), 1);
    }

    #[test]
    fn goi_y_ten() {
        let items = |names: &[&str]| -> Vec<(String, bool)> {
            names.iter().map(|name| (name.to_string(), false)).collect()
        };
        assert_eq!(common_start(&items(&["IMG_01.jpg", "IMG_02.jpg"])), "IMG");
        assert_eq!(common_start(&items(&["a.jpg", "b.jpg"])), "");
        assert_eq!(common_start(&[]), "");
    }
}
