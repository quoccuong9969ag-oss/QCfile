//! Hai nơi không phải thư mục trên ổ đĩa mà app vẫn mở được như thư mục: This PC và Thùng rác.
//! Mỗi nơi mang một đường dẫn riêng, bắt đầu bằng `::` nên không trùng đường dẫn thật nào.

use std::path::{Path, PathBuf};

pub const COMPUTER: &str = "::may-tinh";
pub const BIN: &str = "::thung-rac";

/// Tên và các cách gọi khác, gồm cả mã Windows dùng khi nhờ app khác mở.
const NAMES: [(&str, &str, &[&str]); 2] = [
    (
        COMPUTER,
        "This PC",
        &[
            "máy tính",
            "pc này",
            "::{20d04fe0-3aea-1069-a2d8-08002b30309d}",
            "shell:mycomputerfolder",
        ],
    ),
    (
        BIN,
        "Thùng rác",
        &[
            "recycle bin",
            "::{645ff040-5081-101b-9f08-00aa002f954e}",
            "shell:recyclebinfolder",
        ],
    ),
];

pub fn is_computer(path: &Path) -> bool {
    path == Path::new(COMPUTER)
}
pub fn is_bin(path: &Path) -> bool {
    path == Path::new(BIN)
}
pub fn is_virtual(path: &Path) -> bool {
    is_computer(path) || is_bin(path)
}

/// Người dùng gõ tên nơi này vào thanh địa chỉ, hoặc Windows nhờ app mở nó.
pub fn named(text: &str) -> Option<PathBuf> {
    let text = text.trim().to_lowercase();
    NAMES
        .iter()
        .find(|(path, title, others)| {
            text == *path || text == title.to_lowercase() || others.contains(&&*text)
        })
        .map(|(path, ..)| PathBuf::from(path))
}

/// Tên để hiện: tên thư mục, `C:\` với gốc ổ đĩa, hoặc "This PC".
pub fn title(path: &Path) -> String {
    if let Some((_, title, _)) = NAMES.iter().find(|(known, ..)| path == Path::new(known)) {
        return (*title).to_owned();
    }
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Nơi ở trên một cấp. Trên gốc ổ đĩa là This PC.
pub fn parent(path: &Path) -> Option<PathBuf> {
    if is_virtual(path) {
        return None;
    }
    match path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        Some(parent) => Some(parent.to_owned()),
        None => is_drive(path).then(|| COMPUTER.into()),
    }
}

/// Cùng một nơi, không kể chữ hoa thường và dấu `\` cuối.
pub fn is_same(one: &Path, other: &Path) -> bool {
    let plain = |path: &Path| {
        let text = path.to_string_lossy().to_lowercase();
        text.trim_end_matches('\\').to_owned()
    };
    plain(one) == plain(other)
}

/// `C:\`
pub fn is_drive(path: &Path) -> bool {
    path.to_str().is_some_and(|text| {
        let bytes = text.as_bytes();
        bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..] == br":\"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goi_ten() {
        assert_eq!(named("THÙNG RÁC"), Some(BIN.into()));
        assert_eq!(named(" this pc "), Some(COMPUTER.into()));
        assert_eq!(
            named("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
            Some(COMPUTER.into())
        );
        assert_eq!(named(r"C:\"), None);
        assert_eq!(title(Path::new(BIN)), "Thùng rác");
        assert_eq!(title(Path::new("Kho")), "Kho");
    }

    #[test]
    fn cung_noi() {
        assert!(is_same(Path::new(r"C:\KHO\Ảnh\"), Path::new(r"c:\kho\ảnh")));
        assert!(is_same(Path::new(r"D:\"), Path::new("d:")));
        assert!(!is_same(Path::new(r"C:\Kho"), Path::new(r"C:\Kho 2")));
    }

    #[test]
    fn len_mot_cap() {
        assert_eq!(parent(Path::new(r"C:\")), Some(COMPUTER.into()));
        assert_eq!(parent(Path::new(COMPUTER)), None);
        assert_eq!(parent(Path::new(BIN)), None);
        assert!(!is_drive(Path::new(r"\\may\chung")));
    }
}
