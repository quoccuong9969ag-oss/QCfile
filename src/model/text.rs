//! Bỏ dấu tiếng Việt để lọc, và so tên theo thứ tự số tự nhiên.

use std::cmp::Ordering;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// `Hóa Đơn` thành `hoa don`. Chữ dựng sẵn và chữ tổ hợp cho cùng kết quả.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.nfd()
        .filter(|letter| !is_combining_mark(*letter))
        .flat_map(char::to_lowercase)
        .map(|letter| if letter == 'đ' { 'd' } else { letter })
        .collect()
}

/// Mọi từ trong `query` (đã `fold`) đều có trong `name` (đã `fold`).
pub fn matches(name: &str, query: &str) -> bool {
    query.split_whitespace().all(|word| name.contains(word))
}

/// `2` đứng trước `10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) else {
            return a.len().cmp(&b.len());
        };
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (m, rest_a) = number(a);
            let (n, rest_b) = number(b);
            let order = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
            if order != Ordering::Equal {
                return order;
            }
            (a, b) = (rest_a, rest_b);
        } else {
            if x != y {
                return x.cmp(&y);
            }
            (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
        }
    }
}

/// Dãy số ở đầu, bỏ các số 0 đứng trước, và phần còn lại.
fn number(text: &str) -> (&str, &str) {
    let end = text
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    (digits.trim_start_matches('0'), rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bo_dau() {
        assert_eq!(fold("Hóa Đơn"), "hoa don");
        // Chữ tổ hợp, thường gặp ở file từ máy Mac.
        assert_eq!(fold("Ho\u{301}a đo\u{31b}n"), "hoa don");
        assert_eq!(fold("ƯỚC"), "uoc");
        assert_eq!(fold("😀 A"), "😀 a");
    }

    #[test]
    fn loc_nhieu_tu() {
        assert!(matches(&fold("Hóa đơn 118.pdf"), "118 hoa"));
        assert!(!matches(&fold("Hóa đơn 118.pdf"), "hoa 119"));
        assert!(matches("a", ""));
    }

    #[test]
    fn thu_tu_so() {
        let mut names = vec!["a10", "a2", "a", "b1", "a02b", "a2a"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["a", "a2", "a2a", "a02b", "a10", "b1"]);
        assert_eq!(natural("7", "007"), Ordering::Equal);
    }
}
