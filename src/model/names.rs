//! Luật đặt tên file của Windows và cách chọn tên còn trống.

const RESERVED: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Lý do không đặt được tên này; `None` là đặt được.
pub fn problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("Tên đang trống.");
    }
    if name.chars().any(|c| c < ' ' || r#"\/:*?"<>|"#.contains(c)) {
        return Some(r#"Tên không được có các ký tự \ / : * ? " < > |"#);
    }
    if name.ends_with(['.', ' ']) {
        return Some("Tên không được kết thúc bằng dấu chấm hoặc dấu cách.");
    }
    if is_reserved(name) {
        return Some("Windows giữ riêng tên này (con, prn, aux, nul, com1, lpt1...).");
    }
    if name.encode_utf16().count() > 255 {
        return Some("Tên dài quá 255 ký tự.");
    }
    None
}

fn is_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        return true;
    }
    let port = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    port.is_some_and(|port| {
        let mut letters = port.chars();
        matches!(letters.next(), Some('0'..='9' | '¹' | '²' | '³')) && letters.next().is_none()
    })
}

/// Windows tự bỏ dấu chấm, dấu cách cuối: lệnh xóa `foo.` lại xóa `foo` (PLAN.md, B15).
/// Đường dẫn có một phần như vậy thì không được đưa cho Windows.
pub fn is_misread(path: &str) -> bool {
    path.split('\\')
        .any(|part| part.ends_with(['.', ' ']) || is_reserved(part))
}

/// Tách tên thành phần đầu và đuôi: `a.b.txt` thành (`a.b`, `.txt`).
pub fn split(name: &str, is_dir: bool) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && !is_dir => name.split_at(at),
        _ => (name, ""),
    }
}

/// `tên.txt`, rồi `tên (2).txt`, `tên (3).txt`... cho tới khi `taken` trả lời là chưa có.
pub fn free(name: &str, is_dir: bool, mut taken: impl FnMut(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (stem, extension) = split(name, is_dir);
    // `tên (2)` đã có thì thành `tên (3)`, không thành `tên (2) (2)`.
    let base = stem
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.len() < 5 && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(stem, |(base, _)| base);
    (2u64..)
        .map(|n| format!("{base} ({n}){extension}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_cam() {
        for bad in [
            "", "a:b", "a?", "a.", "a ", "nul", "NUL.txt", "com1", "Lpt9.x", "a\tb",
        ] {
            assert!(problem(bad).is_some(), "{bad}");
        }
        for good in [
            "a",
            ".gitignore",
            "Hóa đơn.pdf",
            "console",
            "com10",
            "comet",
            "a..b",
        ] {
            assert!(problem(good).is_none(), "{good}");
        }
    }

    #[test]
    fn duong_dan_windows_doc_nham() {
        assert!(is_misread(r"C:\a\foo."));
        assert!(is_misread(r"C:\a \b"));
        assert!(is_misread(r"C:\nul\b"));
        assert!(!is_misread(r"C:\a.b\foo.txt"));
        assert!(!is_misread(r"\\may\chung\a"));
    }

    #[test]
    fn ten_trong() {
        let pick = |name: &str, is_dir, have: &[&str]| free(name, is_dir, |n| have.contains(&n));
        assert_eq!(pick("a.txt", false, &[]), "a.txt");
        assert_eq!(pick("a.txt", false, &["a.txt"]), "a (2).txt");
        assert_eq!(pick("a.txt", false, &["a.txt", "a (2).txt"]), "a (3).txt");
        assert_eq!(pick("a (2).txt", false, &["a (2).txt"]), "a (3).txt");
        assert_eq!(pick("b.1", true, &["b.1"]), "b.1 (2)");
        assert_eq!(pick(".env", false, &[".env"]), ".env (2)");
        assert_eq!(pick("x (2020).txt", false, &["x (2020).txt"]), "x (2).txt");
    }
}
